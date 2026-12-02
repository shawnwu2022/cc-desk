//! Application-owned document/launch composition. Never deserialized authority.
use super::document::{native::build_main, DocumentBinding, DOCUMENT_HEADER};
use super::launch_service::{LaunchService, NativeRun, RunAccess};
use super::output_route::{parse_channel, CHANNEL_HEADER};
use super::profiles::error;
use super::run_registry::{LaunchPhase, LaunchStatus, RunKey};
use super::snapshot::CallerIdentity;
use super::storage::WorkspaceRepository;
use super::types::SafeError;
use crate::run_supervisor::NativeRunSupervisor;
use crate::terminal_input::{
    InputAbortRequest, InputBeginRequest, InputChunkRequest, InputCommitRequest, InputStager,
    InputWriteReceipt, ProtocolInputRequest, ProtocolWriteReceipt,
};
use crate::terminal_transport::{OutputAck, OutputFrame, TerminalTransports};
use parking_lot::Mutex;
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::http::HeaderMap;
use tauri::ipc::{InvokeBody, Request};
use tauri::utils::config::{Config, FrontendDist, WindowConfig};
use tauri::{Manager, Runtime, Url, Webview, WebviewUrl, WebviewWindow};

#[cfg(all(feature = "remote-observer", windows))]
#[path = "native_management_portfolio.rs"]
mod native_management_portfolio;
#[cfg(all(feature = "remote-observer", windows))]
pub(crate) use native_management_portfolio::ManagementPortfolio;

#[cfg(all(feature = "remote-observer", windows))]
#[allow(dead_code)] // No route enabled until the independent management owner is installed.
#[path = "native_management_transport.rs"]
mod native_management_transport;
#[cfg(all(feature = "remote-observer", windows))]
#[allow(unused_imports)]
pub(crate) use native_management_transport::{ManagementRenameAdmission, WorkbenchReferences};

#[cfg(all(feature = "remote-host", windows))]
pub(crate) type HostDocumentAdmission<T> = (Arc<DocumentBinding<NativeRun>>, CallerIdentity, T);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StopQuery {
    request_id: String,
    run_id: String,
    generation: u32,
}

pub(crate) fn decode_stop_query(body: &InvokeBody) -> Result<(String, RunKey), SafeError> {
    let InvokeBody::Raw(bytes) = body else {
        return Err(error("RAW_BODY_REQUIRED"));
    };
    if bytes.len() > 1024 {
        return Err(error("REQUEST_TOO_LARGE"));
    }
    let query: StopQuery = serde_json::from_slice(bytes).map_err(|_| error("INVALID_REQUEST"))?;
    if query.generation == 0 {
        return Err(SafeError::invalid("generation"));
    }
    Ok((
        query.request_id,
        RunKey {
            run_id: query.run_id,
            generation: query.generation,
        },
    ))
}

pub(crate) struct NativeRuntime {
    #[cfg(all(windows, feature = "remote-observer"))]
    pub(crate) catalogue_fence: Arc<crate::remote_catalogue_snapshot::Fence>,
    #[cfg(all(windows, feature = "remote-host"))]
    owned_job_starts: Arc<crate::platform::owned_job_launch::OwnedJobLaunchSlot>,
    pub(super) service: Arc<LaunchService>,
    projections: Arc<super::native_projection::service::ProjectionService>,
    binding: Mutex<Option<Arc<DocumentBinding<NativeRun>>>>,
    initialized: AtomicBool,
    transports: Arc<TerminalTransports>,
    inputs: Arc<InputStager>,
    supervisor: Option<Arc<NativeRunSupervisor>>,
}

pub(crate) async fn resize_native_run(
    access: RunAccess,
    size: portable_pty::PtySize,
) -> Result<(), SafeError> {
    // The shared mutation owner may be held by a blocking native write. Never
    // consume an async worker while waiting; retain this exact access in the
    // original blocking task, including if its observer is dropped.
    tauri::async_runtime::spawn_blocking(move || access.resize(size))
        .await
        .map_err(|_| error("RESIZE_TASK_FAILED"))?
}

impl NativeRuntime {
    #[allow(dead_code)] // Staged native WebView harnesses construct isolated runtimes.
    pub(crate) fn new(service: Arc<LaunchService>) -> Self {
        Self::with_components(service, Arc::new(TerminalTransports::new()), None)
    }

    fn with_components(
        service: Arc<LaunchService>,
        transports: Arc<TerminalTransports>,
        supervisor: Option<Arc<NativeRunSupervisor>>,
    ) -> Self {
        Self {
            #[cfg(all(windows, feature = "remote-host"))]
            owned_job_starts: Arc::new(Default::default()),
            projections: Arc::new(super::native_projection::service::ProjectionService::new(
                service.clone(),
            )),
            #[cfg(all(windows, feature = "remote-observer"))]
            catalogue_fence: crate::remote_catalogue_snapshot::production_fence(),
            service,
            binding: Mutex::new(None),
            initialized: AtomicBool::new(false),
            transports,
            inputs: Arc::new(InputStager::new()),
            supervisor,
        }
    }
    #[cfg(all(test, feature = "remote-host"))]
    pub(crate) fn with_owned_components_for_test(
        service: Arc<LaunchService>,
        transports: Arc<TerminalTransports>,
        supervisor: Arc<NativeRunSupervisor>,
    ) -> Self {
        Self::with_components(service, transports, Some(supervisor))
    }

    pub(crate) fn production(
        admission: crate::version_history::maintenance::AdmissionGate,
    ) -> Result<Self, SafeError> {
        let transports = Arc::new(TerminalTransports::new());
        let supervisor = Arc::new(NativeRunSupervisor::new(transports.clone()));
        let mut service = LaunchService::new(
            WorkspaceRepository::open_admitted(
                dirs::home_dir()
                    .ok_or_else(|| error("HOME_UNAVAILABLE"))?
                    .join(".cc-box")
                    .join("cli-workspace.v1.json"),
                admission,
            )?,
            None,
            Some(supervisor.clone()),
        );
        if let Some(observer) = crate::hook_server::observer_host() {
            service = service.with_observer(observer);
        }
        Ok(Self::with_components(
            Arc::new(service),
            transports,
            Some(supervisor),
        ))
    }
    /// Backend-only staging seam: not a JS/IPC registration or an authority
    /// factory. No ordinary launch is switched into Job mode here.
    #[cfg(all(windows, feature = "remote-host"))]
    #[allow(dead_code)]
    pub(crate) fn stage_owned_job_start(
        &self,
        pair: portable_pty::PtyPair,
        command: portable_pty::CommandBuilder,
        ticket: crate::version_history::maintenance::StartTicket,
        job: std::os::windows::io::OwnedHandle,
    ) -> crate::platform::owned_job_launch::JobLaunchObservation {
        self.owned_job_starts.launch(pair, command, ticket, job)
    }
    #[cfg(all(windows, feature = "remote-host", test))]
    pub(crate) fn owned_job_slot_for_test(
        &self,
    ) -> &crate::platform::owned_job_launch::OwnedJobLaunchSlot {
        &self.owned_job_starts
    }
    pub(crate) fn initialize_main<T: Runtime, M: Manager<T>>(
        &self,
        manager: &M,
        window: &WindowConfig,
    ) -> Result<WebviewWindow<T>, SafeError> {
        if self
            .initialized
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(error("DOCUMENT_WINDOW_UNAVAILABLE"));
        }
        let url = expected_main_url(manager.config(), window, tauri::is_dev())?;
        let bound = build_main(manager, window, url, self.service.registry().clone())?;
        *self.binding.lock() = Some(Arc::new(bound.binding));
        Ok(bound.window)
    }
    pub(crate) fn binding(&self) -> Result<Arc<DocumentBinding<NativeRun>>, SafeError> {
        self.binding
            .lock()
            .clone()
            .ok_or_else(|| error("FORBIDDEN"))
    }
    pub(crate) fn diagnostic_capture<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::activity_diagnostics::ControlReply, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, request.headers())?;
        let query = decode_projection(request.body(), 256)?;
        binding
            .diagnostics()
            .control(&caller, query)
            .ok_or_else(|| error("DIAGNOSTICS_STATE_UNAVAILABLE"))
    }

    pub(crate) async fn probe_cli_version<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::launch_service::diagnostic_versions::ProbeResult, SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let query = decode_projection(request.body(), 1024)?;
        let service = self.service.clone();
        tauri::async_runtime::spawn_blocking(move || service.probe_cli_version(&caller, query))
            .await
            .map_err(|_| error("PROBE_STATE_UNKNOWN"))?
    }
    pub(crate) fn cancel_cli_version<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::launch_service::diagnostic_versions::CancelResult, SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let query = decode_projection(request.body(), 1024)?;
        self.service.cancel_cli_version(&caller, query)
    }
    pub(crate) async fn start<T: Runtime>(
        &self,
        webview: Webview<T>,
        request: Request<'_>,
    ) -> Result<LaunchStatus, SafeError> {
        self.start_mode(webview, request, false).await
    }
    /// Explicit native managed NEW-run entry. Provider admission remains Locked;
    /// this is not a JS flag and never adopts an already-running process tree.
    #[cfg(all(windows, feature = "remote-host"))]
    #[allow(dead_code)] // The native provider/UI enablement is a separate locked gate.
    pub(crate) async fn start_managed<T: Runtime>(
        &self,
        webview: Webview<T>,
        request: Request<'_>,
    ) -> Result<LaunchStatus, SafeError> {
        self.start_mode(webview, request, true).await
    }
    #[cfg(all(windows, feature = "remote-host"))]
    #[allow(dead_code)] // Backend managed launcher awaits explicit native provider/UI admission.
    pub(crate) fn start_managed_run(
        &self,
        caller: &CallerIdentity,
        launch: &super::types::LaunchRequest,
        connect: impl FnOnce(
            &LaunchStatus,
        )
            -> Result<super::output_route::OutputRoute<OutputFrame>, SafeError>,
    ) -> Result<LaunchStatus, SafeError> {
        if self.supervisor.is_none() {
            return Err(error("NATIVE_RUNTIME_NOT_READY"));
        }
        let admission = self.service.admit_start()?;
        self.service.start_managed_admitted(
            admission,
            caller,
            launch,
            connect,
            &self.owned_job_starts,
        )
    }
    async fn start_mode<T: Runtime>(
        &self,
        webview: Webview<T>,
        request: Request<'_>,
        managed: bool,
    ) -> Result<LaunchStatus, SafeError> {
        #[cfg(not(all(windows, feature = "remote-host")))]
        let _ = managed;
        let binding = self.binding()?;
        let (caller, launch) = binding.start_native(&webview, &request)?;
        use super::activity_diagnostics::{Stage, Status};
        let trace = binding
            .diagnostics()
            .trace_from_headers(&caller, request.headers());
        if let Some(status) = self.service.registry().existing(&caller, &launch)? {
            if let Some(trace) = trace {
                trace.record(Stage::Backend, Status::Returned);
            }
            return Ok(status);
        }
        let admission = self.service.admit_start()?;
        if let Some(trace) = trace.as_ref() {
            trace.record(Stage::Backend, Status::Started);
        }
        let descriptor = parse_channel(request.headers());
        let proof = request.headers()[DOCUMENT_HEADER].clone();
        let service = self.service.clone();
        #[cfg(all(windows, feature = "remote-host"))]
        let managed_slot = self.owned_job_starts.clone();
        // Keep only validated routing metadata, not the raw body or arbitrary
        // request headers. A replay never evaluates the connect closure.
        let outcome = tauri::async_runtime::spawn_blocking(move || {
            let connect = |_: &LaunchStatus| {
                let id = descriptor?;
                let mut headers = HeaderMap::new();
                headers.insert(DOCUMENT_HEADER, proof);
                headers.insert(
                    CHANNEL_HEADER,
                    format!("__CHANNEL__:{id}")
                        .parse()
                        .map_err(|_| SafeError::invalid("outputChannel"))?,
                );
                binding.channel_native::<_, OutputFrame>(&webview, &headers)
            };
            #[cfg(all(windows, feature = "remote-host"))]
            if managed {
                return service.start_managed_admitted(
                    admission,
                    &caller,
                    &launch,
                    connect,
                    &managed_slot,
                );
            }
            service.start_admitted(admission, &caller, &launch, connect)
        })
        .await
        .unwrap_or_else(|_| Err(error("LAUNCH_STATE_UNKNOWN")));
        #[cfg(all(windows, feature = "remote-observer"))]
        if outcome
            .as_ref()
            .is_ok_and(|receipt| receipt.phase == LaunchPhase::Running)
        {
            // 唤醒桌面预读，不变更现有快照的授权或代际。
            self.catalogue_fence.request_refresh();
        }
        if let Some(trace) = trace {
            let status = match &outcome {
                Ok(receipt) => match receipt.phase {
                    LaunchPhase::Running => Status::Running,
                    LaunchPhase::Failed => Status::Failed,
                    LaunchPhase::Cancelled => Status::Cancelled,
                    LaunchPhase::Indeterminate => Status::Unknown,
                    LaunchPhase::Exited => Status::Exited,
                    LaunchPhase::Reserved | LaunchPhase::Starting => Status::Returned,
                },
                Err(error) => match error.code.as_str() {
                    "LAUNCH_STATE_UNKNOWN" => Status::Unknown,
                    "FORBIDDEN" | "RUN_SUPERVISOR_STOPPING" | "NATIVE_RUNTIME_NOT_READY" => {
                        Status::Blocked
                    }
                    _ => Status::Failed,
                },
            };
            trace.record(Stage::Backend, status);
        }
        outcome
    }
    pub(crate) fn status<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<LaunchStatus, SafeError> {
        self.binding()?.query_native(webview, request)
    }
    pub(crate) async fn prepare_opencode_session<T: Runtime>(
        &self,
        webview: Webview<T>,
        request: Request<'_>,
    ) -> Result<String, SafeError> {
        let (caller, launch) = self.binding()?.start_native(&webview, &request)?;
        let service = self.service.clone();
        tauri::async_runtime::spawn_blocking(move || {
            service.prepare_opencode_session(&caller, &launch)
        })
        .await
        .map_err(|_| error("OPENCODE_SESSION_OUTCOME_UNKNOWN"))?
    }
    pub(crate) fn cancel_launch<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<LaunchStatus, SafeError> {
        // Identical document admission and strict full-request decoding as start;
        // cancellation never reads a new profile or rebuilds a launch snapshot.
        let (caller, launch) = self.binding()?.start_native(webview, request)?;
        self.service.registry().cancel(&caller, &launch)
    }
    pub(crate) fn observer_status<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::observer_status::ObserverStatus, SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let query = decode_projection(request.body(), 4096)?;
        self.service.observer_status(&caller, &query)
    }
    pub(crate) async fn preview_session_delete<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::native_delete::Preview, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, request.headers())?;
        let trace = binding
            .diagnostics()
            .trace_from_headers(&caller, request.headers());
        let query: super::native_delete::PreviewRequest = decode_projection(request.body(), 32768)?;
        query.validate()?;
        let service = self.projections.clone();
        let admitted = caller.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            super::activity_diagnostics::observe(
                trace.as_ref(),
                super::activity_diagnostics::Stage::Backend,
                || service.preview_delete(&admitted, query),
            )
        })
        .await
        .map_err(|_| error("DELETE_UNAVAILABLE"))??;
        self.service.registry().check_caller(&caller)?;
        Ok(result)
    }
    pub(crate) async fn confirm_session_delete<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::native_delete::Receipt, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, request.headers())?;
        let trace = binding
            .diagnostics()
            .trace_from_headers(&caller, request.headers());
        let query: super::native_delete::ConfirmRequest = decode_projection(request.body(), 4096)?;
        query.validate()?;
        let service = self.projections.clone();
        let admitted = caller.clone();
        #[cfg(all(windows, feature = "remote-observer"))]
        let catalogue_fence = self.catalogue_fence.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            #[cfg(all(windows, feature = "remote-observer"))]
            let _catalogue_mutation = catalogue_fence.begin_mutation();
            super::activity_diagnostics::observe(
                trace.as_ref(),
                super::activity_diagnostics::Stage::Backend,
                || service.confirm_delete_observed(&admitted, query, trace.as_ref()),
            )
        })
        .await
        .map_err(|_| error("DELETE_OUTCOME_UNKNOWN"))??;
        self.service.registry().check_caller(&caller)?;
        Ok(result)
    }
    pub(crate) async fn inspect_session_delete<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::native_delete::Receipt, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, request.headers())?;
        let trace = binding
            .diagnostics()
            .trace_from_headers(&caller, request.headers());
        let query: super::native_delete::InspectRequest = decode_projection(request.body(), 4096)?;
        let service = self.projections.clone();
        let admitted = caller.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            super::activity_diagnostics::observe(
                trace.as_ref(),
                super::activity_diagnostics::Stage::Backend,
                || service.inspect_delete(&admitted, query),
            )
        })
        .await
        .map_err(|_| error("DELETE_OUTCOME_UNKNOWN"))??;
        self.service.registry().check_caller(&caller)?;
        Ok(result)
    }
    pub(crate) async fn set_opencode_archive<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::opencode_archive::Receipt, SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let query: super::opencode_archive::Request = decode_projection(request.body(), 32768)?;
        query.validate()?;
        let service = self.projections.clone();
        let admitted = caller.clone();
        #[cfg(all(windows, feature = "remote-observer"))]
        let catalogue_fence = self.catalogue_fence.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            #[cfg(all(windows, feature = "remote-observer"))]
            let _catalogue_mutation = catalogue_fence.begin_mutation();
            service.set_opencode_archive(&admitted, query)
        })
        .await
        .map_err(|_| error("ARCHIVE_OUTCOME_UNKNOWN"))??;
        self.service
            .registry()
            .check_caller(&caller)
            .map_err(|_| error("ARCHIVE_OUTCOME_UNKNOWN"))?;
        Ok(result)
    }
    pub(crate) async fn recycle_session<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::native_recycle::Response, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, request.headers())?;
        let query: super::native_recycle::Request = decode_projection(request.body(), 32768)?;
        query.validate()?;
        let trace = if matches!(query.action.as_str(), "list" | "restore") {
            binding
                .diagnostics()
                .trace_from_headers(&caller, request.headers())
        } else {
            None
        };
        let mutating = query.action != "list";
        let service = self.projections.clone();
        let admitted = caller.clone();
        #[cfg(all(windows, feature = "remote-observer"))]
        let catalogue_fence = self.catalogue_fence.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            #[cfg(all(windows, feature = "remote-observer"))]
            let _catalogue_mutation = mutating.then(|| catalogue_fence.begin_mutation());
            super::activity_diagnostics::observe(
                trace.as_ref(),
                super::activity_diagnostics::Stage::Backend,
                || service.recycle(&admitted, query),
            )
        })
        .await
        .map_err(|_| error("RECYCLE_OUTCOME_UNKNOWN"))??;
        self.service
            .registry()
            .check_caller(&caller)
            .map_err(|failure| {
                if mutating {
                    error("RECYCLE_OUTCOME_UNKNOWN")
                } else {
                    failure
                }
            })?;
        Ok(result)
    }
    pub(crate) async fn archive_session<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::native_archive::ArchiveReceipt, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, request.headers())?;
        let trace = binding
            .diagnostics()
            .trace_from_headers(&caller, request.headers());
        let query: super::native_archive::ArchiveRequest =
            decode_projection(request.body(), 32768)?;
        query.validate()?;
        let service = self.projections.clone();
        let admitted = caller.clone();
        #[cfg(all(windows, feature = "remote-observer"))]
        let catalogue_fence = self.catalogue_fence.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            #[cfg(all(windows, feature = "remote-observer"))]
            let _catalogue_mutation = catalogue_fence.begin_mutation();
            super::activity_diagnostics::observe(
                trace.as_ref(),
                super::activity_diagnostics::Stage::Backend,
                || service.archive_observed(&admitted, query, trace.as_ref()),
            )
        })
        .await
        .map_err(|_| error("ARCHIVE_OUTCOME_UNKNOWN"))??;
        self.service.registry().check_caller(&caller)?;
        Ok(result)
    }
    pub(crate) async fn rename_session<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<super::native_rename::RenameReceipt, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, request.headers())?;
        let trace = binding
            .diagnostics()
            .trace_from_headers(&caller, request.headers());
        let query: super::native_rename::RenameRequest = decode_projection(request.body(), 32768)?;
        query.validate()?;
        let service = self.projections.clone();
        let admitted = caller.clone();
        #[cfg(all(windows, feature = "remote-observer"))]
        let catalogue_fence = self.catalogue_fence.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            #[cfg(all(windows, feature = "remote-observer"))]
            let _catalogue_mutation = catalogue_fence.begin_mutation();
            super::activity_diagnostics::observe(
                trace.as_ref(),
                super::activity_diagnostics::Stage::Backend,
                || service.rename_observed(&admitted, query, trace.as_ref()),
            )
        })
        .await
        .map_err(|_| error("RENAME_OUTCOME_UNKNOWN"))??;
        self.service.registry().check_caller(&caller)?;
        Ok(result)
    }
    pub(crate) async fn session_index_maintenance<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<crate::session_index_maintenance::MaintenanceStatus, SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let query: crate::session_index_maintenance::MaintenanceRequest =
            decode_projection(request.body(), 4096)?;
        let registry = self.service.registry().clone();
        tauri::async_runtime::spawn_blocking(move || {
            registry.check_caller(&caller)?;
            if query.action == "begin" {
                crate::session_index_maintenance::production()
                    .release_revoked(|owner| registry.check_caller(owner).is_ok());
            }
            crate::session_index_maintenance::production().apply_checked(
                &caller,
                &query.id,
                &query.action,
                || registry.check_caller(&caller),
            )
        })
        .await
        .map_err(|_| error("MAINTENANCE_UNAVAILABLE"))?
    }
    pub(crate) fn ack_output<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<(), SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let ack: OutputAck = decode_projection(request.body(), 1024)?;
        self.transports.ack(&caller, &ack)?;
        Ok(())
    }

    /// 恢复 CLI 自身归档的会话。归档状态属于 CLI，Desk 只把 `codex unarchive`
    /// 这条意图交给同一套 profile/环境授权去执行；不建立 tab、不注册 run。
    pub(crate) async fn unarchive<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<(), SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, request.headers())?;
        let trace = binding
            .diagnostics()
            .trace_from_headers(&caller, request.headers());
        let query: super::types::UnarchiveRequest = decode_projection(request.body(), 4096)?;
        query.validate()?;
        let service = self.service.clone();
        let admitted = caller.clone();
        let projections = self.projections.clone();
        #[cfg(all(windows, feature = "remote-observer"))]
        let catalogue_fence = self.catalogue_fence.clone();
        tauri::async_runtime::spawn_blocking(move || {
            #[cfg(all(windows, feature = "remote-observer"))]
            let _catalogue_mutation = catalogue_fence.begin_mutation();
            // 恢复前必须收敛同一物理根的旧归档未知写，不能凭前端普通历史读取放行。
            super::activity_diagnostics::observe(
                trace.as_ref(),
                super::activity_diagnostics::Stage::Backend,
                || {
                    projections.reconcile_before_unarchive(&admitted, &query)?;
                    service.run_command_observed(
                        &admitted,
                        &query.to_launch_request(),
                        trace.clone(),
                    )
                },
            )
        })
        .await
        .map_err(|_| error("LAUNCH_STATE_UNKNOWN"))??;
        self.service.registry().check_caller(&caller)?;
        Ok(())
    }

    pub(crate) async fn projection_scope<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<
        super::native_projection::wire::SourceRef,
        super::native_projection::diagnostics::ProjectionFailure,
    > {
        use super::native_projection::diagnostics::ProjectionStage as Stage;
        let caller = self
            .binding()
            .and_then(|binding| binding.admit_native(webview, request.headers()))
            .map_err(|e| Stage::ScopeDocumentAdmission.failure(e))?;
        let target: super::native_projection::wire::ScopeTarget =
            decode_projection(request.body(), 4096)
                .map_err(|e| Stage::ScopeRequestDecode.failure(e))?;
        target
            .validate()
            .map_err(|e| Stage::ScopeRequestValidation.failure(e))?;
        let service = self.projections.clone();
        let admitted = caller.clone();
        let value = tauri::async_runtime::spawn_blocking(move || {
            service.scope_diagnosed(&admitted, &target)
        })
        .await
        .map_err(|_| Stage::ScopeTask.failure(error("SOURCE_TASK_FAILED")))??;
        self.projections
            .check_caller(&caller)
            .map_err(|e| Stage::ScopeResponseAdmission.failure(e))?;
        Ok(value)
    }
    /// The desktop owns these selectors; a phone request supplies only a list mode.
    #[cfg(all(windows, feature = "remote-observer"))]
    #[allow(dead_code)]
    pub(crate) fn retain_owner_catalogue(
        &self,
        caller: &CallerIdentity,
        target: &super::native_projection::wire::ScopeTarget,
    ) -> Result<super::native_projection::catalogue_history_source::RetainedHistory, SafeError>
    {
        self.binding()?.check_admitted(caller)?;
        let source = self
            .projections
            .scope_diagnosed(caller, target)
            .map_err(|_| error("REMOTE_CATALOGUE_SOURCE_UNAVAILABLE"))?;
        self.projections
            .retain_remote_catalogue_source(caller, source)
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    #[allow(dead_code)]
    pub(crate) fn read_owner_catalogue(
        &self,
        caller: &CallerIdentity,
        retained: &super::native_projection::catalogue_history_source::RetainedHistory,
        epoch: super::types::WireU64,
        mode: cc_desk_remote_security::session_catalogue::ListMode,
        current: impl Fn() -> Result<(), SafeError>,
    ) -> Result<Vec<cc_desk_remote_security::session_catalogue::DisplayRow>, SafeError> {
        let rows = self.read_owner_catalogue_rows(caller, retained, epoch, &current, None, false)?;
        let scope = std::collections::BTreeSet::from([retained.key()]);
        let projection = cc_desk_remote_security::session_catalogue::list(mode, &scope, &rows)
            .map_err(|_| error("REMOTE_CATALOGUE_SOURCE_CHANGED"))?;
        current()?;
        Ok(projection)
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    pub(crate) fn check_owner_catalogue_sources(
        &self,
        caller: &CallerIdentity,
        portfolio: &ManagementPortfolio,
    ) -> Result<(), SafeError> {
        for retained in &portfolio.sources {
            self.projections
                .check_retained_remote_catalogue(caller, retained)?;
        }
        Ok(())
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    pub(crate) fn build_owner_ordinary_catalogue(
        &self,
        caller: &CallerIdentity,
        portfolio: &ManagementPortfolio,
        epoch: super::types::WireU64,
        current: impl Fn() -> Result<(), SafeError>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<cc_desk_remote_security::session_catalogue::RetainedCatalogueRow>, SafeError>
    {
        self.build_owner_catalogue_for(
            caller,
            portfolio,
            epoch,
            cc_desk_remote_security::session_catalogue::ListMode::Sessions,
            current,
            cancelled,
        )
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    pub(crate) fn build_owner_catalogue_for(
        &self,
        caller: &CallerIdentity,
        portfolio: &ManagementPortfolio,
        epoch: super::types::WireU64,
        mode: cc_desk_remote_security::session_catalogue::ListMode,
        current: impl Fn() -> Result<(), SafeError>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<cc_desk_remote_security::session_catalogue::RetainedCatalogueRow>, SafeError>
    {
        let check = || {
            current()?;
            self.check_owner_management_portfolio(caller, portfolio)
        };
        check()?;
        let mut snapshot = cc_desk_remote_security::session_catalogue::OrdinaryPortfolio::default();
        for retained in &portfolio.sources {
            let rows =
                self.read_owner_catalogue_rows(caller, retained, epoch, &check, Some(cancelled), true)?;
            snapshot
                .push(retained.key(), rows)
                .map_err(|_| error("REMOTE_CATALOGUE_READ_BUDGET"))?;
        }
        let result = snapshot
            .finish_retained_for(mode)
            .map_err(|_| error("REMOTE_CATALOGUE_READ_BUDGET"))?;
        check()?;
        Ok(result)
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    fn read_owner_catalogue_rows(
        &self,
        caller: &CallerIdentity,
        retained: &super::native_projection::catalogue_history_source::RetainedHistory,
        epoch: super::types::WireU64,
        current: impl Fn() -> Result<(), SafeError>,
        background_cancelled: Option<&dyn Fn() -> bool>,
        full_phone: bool,
    ) -> Result<Vec<cc_desk_remote_security::session_catalogue::SourceRow>, SafeError> {
        self.binding()?.check_admitted(caller)?;
        let mut rows = self.projections.read_remote_catalogue_source(
            caller,
            retained,
            epoch,
            &current,
            background_cancelled,
            full_phone,
        )?;
        current()?;
        let source = retained.source();
        let registry = self.service.registry();
        match source.cli {
            super::types::CliKind::Codex => retained.apply_owned_lifecycle(
                &mut rows,
                registry.codex_catalogue_lifecycle(
                    caller,
                    &source.profile_id,
                    source.profile_revision,
                    &source.source_root_key,
                )?,
            ),
            super::types::CliKind::Opencode => retained.apply_opencode_owned_lifecycle(
                &mut rows,
                registry.opencode_catalogue_lifecycle(
                    caller,
                    &source.profile_id,
                    source.profile_revision,
                    &source.source_root_key,
                )?,
            ),
            super::types::CliKind::Claude => retained.apply_claude_owned_lifecycle(
                &mut rows,
                registry.claude_catalogue_lifecycle(
                    caller,
                    &source.profile_id,
                    source.profile_revision,
                    &source.source_root_key,
                )?,
            ),
            _ => return Err(error("REMOTE_CATALOGUE_SOURCE_UNAVAILABLE")),
        }
        current()?;
        Ok(rows)
    }

    pub(crate) async fn projection_read<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<
        super::native_projection::wire::ProjectionResult,
        super::native_projection::diagnostics::ProjectionFailure,
    > {
        use super::native_projection::diagnostics::ProjectionStage as Stage;
        let caller = self
            .binding()
            .and_then(|binding| binding.admit_native(webview, request.headers()))
            .map_err(|e| Stage::ReadDocumentAdmission.failure(e))?;
        let query: super::native_projection::wire::ReadRequest =
            decode_projection(request.body(), 16384)
                .map_err(|e| Stage::ReadRequestDecode.failure(e))?;
        query
            .validate()
            .map_err(|e| Stage::ReadRequestValidation.failure(e))?;
        let service = self.projections.clone();
        let admitted = caller.clone();
        let value =
            tauri::async_runtime::spawn_blocking(move || service.read_diagnosed(&admitted, &query))
                .await
                .map_err(|_| Stage::ReadTask.failure(error("SOURCE_TASK_FAILED")))??;
        self.projections
            .check_caller(&caller)
            .map_err(|e| Stage::ReadResponseAdmission.failure(e))?;
        Ok(value)
    }
    fn admit_run_key<T: Runtime>(
        &self,
        webview: &Webview<T>,
        headers: &HeaderMap,
        body: &InvokeBody,
    ) -> Result<(CallerIdentity, RunKey), SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, headers)?;
        let InvokeBody::Raw(bytes) = body else {
            return Err(error("RAW_BODY_REQUIRED"));
        };
        if bytes.len() > 1024 {
            return Err(error("REQUEST_TOO_LARGE"));
        }
        let query: NativeRunQuery =
            serde_json::from_slice(bytes).map_err(|_| error("INVALID_REQUEST"))?;
        if query.generation == 0 {
            return Err(SafeError::invalid("generation"));
        }
        let run = RunKey {
            run_id: query.run_id,
            generation: query.generation,
        };
        self.service.registry().check_run(&caller, &run)?;
        Ok((caller, run))
    }

    fn admit_stop<T: Runtime>(
        &self,
        webview: &Webview<T>,
        headers: &HeaderMap,
        body: &InvokeBody,
    ) -> Result<(CallerIdentity, LaunchStatus), SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, headers)?;
        let (request_id, run) = decode_stop_query(body)?;
        let receipt = self
            .service
            .registry()
            .admit_run(&caller, &run, &request_id)?;
        Ok((caller, receipt))
    }

    /// Shared native admission for later input/resize/snapshot adapters.
    /// An acquired access rechecks caller/run ownership again at each operation.
    #[allow(dead_code)] // D17 operation adapters use this authenticated port.
    pub(crate) fn access<T: Runtime>(
        &self,
        webview: &Webview<T>,
        headers: &HeaderMap,
        body: &InvokeBody,
    ) -> Result<RunAccess, SafeError> {
        let (caller, run) = self.admit_run_key(webview, headers, body)?;
        self.service.access(&caller, &run)
    }

    pub(crate) fn input_begin<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<(), SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let input: InputBeginRequest = decode_projection(request.body(), 4096)?;
        let run = input_run_key(&input.run_id, input.generation)?;
        let _access = self.service.access(&caller, &run)?;
        self.inputs.begin(&caller, &input)
    }

    pub(crate) fn input_chunk<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<(), SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let input: InputChunkRequest = decode_projection(request.body(), 512 * 1024)?;
        let run = input_run_key(&input.run_id, input.generation)?;
        let _access = self.service.access(&caller, &run)?;
        self.inputs.chunk(&caller, &input)
    }

    pub(crate) fn input_abort<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<(), SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let input: InputAbortRequest = decode_projection(request.body(), 4096)?;
        let run = input_run_key(&input.run_id, input.generation)?;
        self.service.registry().check_run(&caller, &run)?;
        self.inputs.abort(&caller, &input)
    }

    pub(crate) async fn input_commit<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<InputWriteReceipt, SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let input: InputCommitRequest = decode_projection(request.body(), 4096)?;
        let run = input_run_key(&input.run_id, input.generation)?;
        let access = self.service.access(&caller, &run)?;
        let inputs = self.inputs.clone();
        tauri::async_runtime::spawn_blocking(move || {
            inputs.commit(&caller, &input, |bytes| {
                let result = access.write_frame(bytes)?;
                Ok(result)
            })
        })
        .await
        .map_err(|_| error("INPUT_TASK_FAILED"))?
    }

    pub(crate) async fn input_protocol<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<ProtocolWriteReceipt, SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let input: ProtocolInputRequest = decode_projection(request.body(), 512 * 1024)?;
        self.inputs.validate_protocol(&caller, &input)?;
        let run = input_run_key(&input.run_id, input.generation)?;
        let access = self.service.access(&caller, &run)?;
        tauri::async_runtime::spawn_blocking(move || {
            access.protocol_frame(&input.bytes, input.protocol_source.as_ref())
        })
        .await
        .map_err(|_| error("INPUT_TASK_FAILED"))?
    }

    pub(crate) async fn resize<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<crate::terminal_input::NativeResizeReceipt, SafeError> {
        let caller = self.binding()?.admit_native(webview, request.headers())?;
        let input: ResizeRequest = decode_projection(request.body(), 4096)?;
        if input.generation == 0 || input.cols == 0 || input.rows == 0 {
            return Err(error("INVALID_REQUEST"));
        }
        let run = input_run_key(&input.run_id, input.generation)?;
        let access = self.service.access(&caller, &run)?;
        let current = access.clone();
        resize_native_run(
            access,
            portable_pty::PtySize {
                rows: input.rows,
                cols: input.cols,
                pixel_width: 0,
                pixel_height: 0,
            },
        )
        .await?;
        Ok(current.resize_receipt())
    }

    pub(crate) fn stop<T: Runtime>(
        &self,
        webview: &Webview<T>,
        request: &Request<'_>,
    ) -> Result<(), SafeError> {
        let (caller, receipt) = self.admit_stop(webview, request.headers(), request.body())?;
        self.supervisor
            .as_ref()
            .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?
            .stop(&caller, &receipt)
    }

    #[cfg(all(feature = "remote-host", windows))]
    pub(crate) fn admit_host_document<T: serde::de::DeserializeOwned, R: Runtime>(
        &self,
        webview: &Webview<R>,
        headers: &HeaderMap,
        body: &InvokeBody,
    ) -> Result<HostDocumentAdmission<T>, SafeError> {
        self.admit_host_document_with_limit(webview, headers, body, 1024)
    }

    #[cfg(all(feature = "remote-host", windows))]
    pub(crate) fn admit_host_document_with_limit<T: serde::de::DeserializeOwned, R: Runtime>(
        &self,
        webview: &Webview<R>,
        headers: &HeaderMap,
        body: &InvokeBody,
        limit: usize,
    ) -> Result<HostDocumentAdmission<T>, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, headers)?;
        let input = decode_projection(body, limit)?;
        binding.check_admitted(&caller)?;
        Ok((binding, caller, input))
    }
    #[cfg(all(feature = "remote-host", windows))]
    pub(crate) fn admit_owner_share_run(
        &self,
        caller: &CallerIdentity,
        run_id: String,
        generation: u32,
    ) -> Result<crate::run_supervisor::NativeRunAdmission, SafeError> {
        self.binding()?.check_admitted(caller)?;
        let run = input_run_key(&run_id, generation)?;
        let access = self.service.access(caller, &run)?;
        self.supervisor
            .as_ref()
            .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?
            .admit_remote_run(access, &run)
    }
    #[cfg(all(feature = "remote-host", windows))]
    pub(crate) fn admit_host_configuration<T: Runtime>(
        &self,
        webview: &Webview<T>,
        headers: &HeaderMap,
        body: &InvokeBody,
    ) -> Result<crate::remote_host_configuration::ConfigurationAdmission, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, headers)?;
        let input: crate::remote_host_configuration::ConfigurationRequest =
            decode_projection(body, 24576)?;
        if input.generation == 0 || input.run_id.len() > 256 || input.candidate_json.len() > 16384 {
            return Err(error("INVALID_REQUEST"));
        }
        let run = RunKey {
            run_id: input.run_id,
            generation: input.generation,
        };
        self.service.registry().check_run(&caller, &run)?;
        let access = self.service.access(&caller, &run)?;
        let admission = self
            .supervisor
            .as_ref()
            .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?
            .admit_remote_run(access, &run)?;
        Ok((binding, caller, admission, input.candidate_json))
    }
    #[cfg(all(feature = "remote-host", windows))]
    pub(crate) fn admit_host_candidate_discard<T: Runtime>(
        &self,
        webview: &Webview<T>,
        headers: &HeaderMap,
        body: &InvokeBody,
    ) -> Result<crate::remote_host_configuration::DiscardAdmission, SafeError> {
        let binding = self.binding()?;
        let caller = binding.admit_native(webview, headers)?;
        let input: crate::remote_host_configuration::DiscardRequest =
            decode_projection(body, 1024)?;
        if input.generation == 0 || input.run_id.len() > 256 {
            return Err(error("INVALID_REQUEST"));
        }
        let receipt = crate::remote_host_configuration::receipt(&input.receipt)?;
        let run = RunKey {
            run_id: input.run_id,
            generation: input.generation,
        };
        self.service.registry().check_run(&caller, &run)?;
        let access = self.service.access(&caller, &run)?;
        let admission = self
            .supervisor
            .as_ref()
            .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?
            .admit_remote_run(access, &run)?;
        Ok((binding, caller, admission, receipt))
    }
    /// A native provider must first obtain the existing exact run capability.
    #[cfg(feature = "remote-host")]
    #[allow(
        dead_code,
        reason = "native Host provider remains Locked; no JS pin factory"
    )]
    pub(crate) fn pin_remote_run(
        &self,
        caller: &CallerIdentity,
        run: &RunKey,
    ) -> Result<crate::run_supervisor::NativeRunPin, SafeError> {
        let _access = self.service.access(caller, run)?;
        Ok(self
            .supervisor
            .as_ref()
            .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?
            .pin_shutdown(run))
    }
    /// Native provider callers must present the actual current document request;
    /// no IPC field, shutdown pin or metadata can mint this admission.
    #[cfg(feature = "remote-host")]
    pub(crate) fn admit_remote_run<T: Runtime>(
        &self,
        webview: &Webview<T>,
        headers: &HeaderMap,
        body: &InvokeBody,
    ) -> Result<crate::run_supervisor::NativeRunAdmission, SafeError> {
        let (caller, run) = self.admit_run_key(webview, headers, body)?;
        let access = self.service.access(&caller, &run)?;
        self.supervisor
            .as_ref()
            .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?
            .admit_remote_run(access, &run)
    }

    #[cfg(feature = "remote-host")]
    pub(crate) fn admit_host_control<T: Runtime>(
        &self,
        webview: &Webview<T>,
        headers: &HeaderMap,
        body: &InvokeBody,
    ) -> Result<
        (
            Arc<DocumentBinding<NativeRun>>,
            CallerIdentity,
            crate::run_supervisor::NativeRunAdmission,
        ),
        SafeError,
    > {
        let (caller, run) = self.admit_run_key(webview, headers, body)?;
        let binding = self.binding()?;
        binding.check_admitted(&caller)?;
        let access = self.service.access(&caller, &run)?;
        let admission = self
            .supervisor
            .as_ref()
            .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?
            .admit_remote_run(access, &run)?;
        Ok((binding, caller, admission))
    }

    #[cfg(feature = "remote-host")]
    pub(crate) fn owns_remote_pin(&self, pin: &crate::run_supervisor::NativeRunPin) -> bool {
        self.supervisor
            .as_ref()
            .is_some_and(|s| s.owns_live_pin(pin))
    }

    #[cfg(feature = "remote-host")]
    pub(crate) fn begin_host_shutdown(
        self: &Arc<Self>,
        pins: Vec<crate::run_supervisor::NativeRunPin>,
    ) -> HostNativeShutdown {
        self.begin_shutdown_contract(pins, false)
    }

    #[cfg(feature = "remote-host")]
    pub(crate) fn begin_local_desktop_shutdown(
        self: &Arc<Self>,
        _permit: crate::remote_host::LocalDesktopExit,
    ) -> HostNativeShutdown {
        self.begin_shutdown_contract(Vec::new(), true)
    }

    #[cfg(feature = "remote-host")]
    fn begin_shutdown_contract(
        self: &Arc<Self>,
        mut pins: Vec<crate::run_supervisor::NativeRunPin>,
        local_contract: bool,
    ) -> HostNativeShutdown {
        self.service.begin_shutdown();
        #[cfg(windows)]
        if let Some(supervisor) = &self.supervisor {
            for pin in if local_contract {
                Vec::new()
            } else {
                supervisor.shutdown_inventory_pins()
            } {
                if !pins.iter().any(|current| current.key() == pin.key()) {
                    pins.push(pin);
                }
            }
        }
        #[cfg(windows)]
        self.owned_job_starts.close_admission();
        if let Some(binding) = self.binding.lock().as_ref().cloned() {
            binding.revoke();
        }
        let (stop, unknown) = if pins.is_empty() {
            (None, false)
        } else {
            match self
                .supervisor
                .as_ref()
                .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))
                .and_then(|s| s.begin_shutdown_owned(pins))
            {
                Ok(stop) => (Some(stop), false),
                Err(_) => (None, true),
            }
        };
        // Retain the original legacy shutdown call; it can block and is never
        // aborted. Its five-second return is NOT run/IO/command retirement proof.
        // Any remote native pin therefore still yields Unknown below.
        let original = self.clone();
        let desktop = std::thread::Builder::new()
            .name("remote-desktop-stop".into())
            .spawn(move || original.shutdown());
        let (desktop, failed) = match desktop {
            Ok(job) => (Some(job), false),
            Err(_) => (None, true),
        };
        HostNativeShutdown {
            commands: Some(self.service.clone()),
            inventory: self.supervisor.clone(),
            #[cfg(windows)]
            owned_job_starts: self.owned_job_starts.clone(),
            stop,
            desktop,
            joined: failed,
            unknown: unknown || failed,
            local_contract,
        }
    }

    pub(crate) fn shutdown(&self) {
        self.service.begin_shutdown();
        #[cfg(all(windows, feature = "remote-host"))]
        self.owned_job_starts.close_admission();
        // Revoke document/output authority before waiting for process reaping.
        // A closing main-thread WebView must not be required to service new
        // url/resource-table getters from an output sender while shutdown waits.
        if let Some(binding) = self.binding.lock().as_ref().cloned() {
            binding.revoke();
        }
        if let Some(supervisor) = &self.supervisor {
            supervisor.shutdown();
        }
        self.service.wait_for_commands();
        #[cfg(all(windows, feature = "remote-host"))]
        // The existing owned blocking stop worker keeps this exact runtime.
        // Unknown stays registered; a timeout is never converted into no-owner.
        while self.owned_job_starts.cleanup_step()
            == crate::platform::owned_job_launch::JobLaunchObservation::Pending
        {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
}

#[cfg(feature = "remote-host")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HostNativeObservation {
    Pending,
    OwnedSessionReleased,
    NoRemoteNativeResources,
    // Original local direct-root contract only, never full IO/process-tree retirement.
    LocalDesktopStopped,
    Unknown,
}
#[cfg(feature = "remote-host")]
pub(crate) struct HostNativeShutdown {
    local_contract: bool,
    commands: Option<Arc<LaunchService>>,
    inventory: Option<Arc<NativeRunSupervisor>>,
    #[cfg(windows)]
    owned_job_starts: Arc<crate::platform::owned_job_launch::OwnedJobLaunchSlot>,
    stop: Option<crate::run_supervisor::NativeShutdown>,
    desktop: Option<std::thread::JoinHandle<()>>,
    joined: bool,
    unknown: bool,
}
#[cfg(feature = "remote-host")]
impl HostNativeShutdown {
    pub(crate) fn covers_pin(&self, pin: &crate::run_supervisor::NativeRunPin) -> bool {
        self.stop.as_ref().is_some_and(|stop| stop.covers_pin(pin))
    }
    #[cfg(all(test, windows))]
    pub(crate) fn test_original_managed_facts(
        &mut self,
        run: &RunKey,
    ) -> Option<crate::run_supervisor::ManagedRetirementFacts> {
        self.stop.as_mut()?.managed_retirement(run)
    }
    #[cfg(test)]
    pub(crate) fn from_owned_worker_for_test(worker: std::thread::JoinHandle<()>) -> Self {
        Self {
            local_contract: false,
            commands: None, // This fixture has no command service or child.
            inventory: None,
            #[cfg(windows)]
            owned_job_starts: Arc::new(Default::default()),
            stop: None,
            desktop: Some(worker),
            joined: false,
            unknown: false,
        }
    }
    #[cfg(test)]
    pub(crate) fn from_command_worker_for_test(
        service: Arc<LaunchService>,
        worker: std::thread::JoinHandle<()>,
        native: Option<crate::run_supervisor::NativeShutdown>,
    ) -> Self {
        service.begin_shutdown();
        let mut stop = Self::from_owned_worker_for_test(worker);
        stop.commands = Some(service);
        stop.stop = native;
        stop
    }
    pub(crate) fn observe(&mut self) -> HostNativeObservation {
        let commands = self
            .commands
            .as_ref()
            .map(|service| service.command_shutdown_observation());
        #[cfg(windows)]
        let job_start = self.owned_job_starts.observe();
        if self.desktop.as_ref().is_some_and(|job| job.is_finished()) {
            self.unknown |= self
                .desktop
                .take()
                .expect("owned finished desktop stop")
                .join()
                .is_err();
            self.joined = true;
        }
        // Poll all owned stop jobs even if another resource is already unknown.
        let native = self.stop.as_mut().and_then(|stop| stop.observe_all());
        #[cfg(windows)]
        let job_pending =
            job_start == crate::platform::owned_job_launch::JobLaunchObservation::Pending;
        #[cfg(not(windows))]
        let job_pending = false;
        if !self.joined
            || commands == Some(super::launch_service::CommandShutdownObservation::Pending)
            || job_pending
            || native == Some(crate::run_supervisor::NativeShutdownObservation::Pending)
        {
            return HostNativeObservation::Pending;
        }
        #[cfg(windows)]
        let job_unknown =
            job_start != crate::platform::owned_job_launch::JobLaunchObservation::Empty;
        #[cfg(not(windows))]
        let job_unknown = false;
        if self.local_contract {
            return if !self.unknown
                && commands == Some(super::launch_service::CommandShutdownObservation::Joined)
                && !job_unknown
                && self
                    .inventory
                    .as_ref()
                    .is_some_and(|s| s.local_desktop_stopped())
            {
                HostNativeObservation::LocalDesktopStopped
            } else {
                HostNativeObservation::Unknown
            };
        }
        if self.unknown
            || commands == Some(super::launch_service::CommandShutdownObservation::Unknown)
            || job_unknown
            || matches!(
                native,
                Some(crate::run_supervisor::NativeShutdownObservation::Unknown { .. })
            )
            || self
                .inventory
                .as_ref()
                .is_some_and(|supervisor| supervisor.has_unattested_native_inventory())
        {
            HostNativeObservation::Unknown
        } else if native
            == Some(crate::run_supervisor::NativeShutdownObservation::OwnedSessionReleased)
        {
            HostNativeObservation::OwnedSessionReleased
        } else {
            HostNativeObservation::NoRemoteNativeResources
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResizeRequest {
    run_id: String,
    generation: u32,
    cols: u16,
    rows: u16,
}

fn input_run_key(run_id: &str, generation: u32) -> Result<RunKey, SafeError> {
    if run_id.is_empty() || run_id.contains('\0') {
        return Err(SafeError::invalid("runId"));
    }
    if generation == 0 {
        return Err(SafeError::invalid("generation"));
    }
    Ok(RunKey {
        run_id: run_id.to_string(),
        generation,
    })
}

/// Suppress only the automatic main window; preserve every other configuration.
/// The same config is used by initialize_main during serialized backend setup.
pub(crate) fn take_main_config(config: &mut Config) -> Result<WindowConfig, SafeError> {
    if config
        .app
        .windows
        .iter()
        .filter(|window| window.label == "main")
        .count()
        != 1
    {
        return Err(error("DOCUMENT_WINDOW_UNAVAILABLE"));
    }
    let main = config
        .app
        .windows
        .iter_mut()
        .find(|window| window.label == "main")
        .unwrap();
    let original = main.clone();
    main.create = false;
    Ok(original)
}

/// 对照已锁定 Tauri 2.11.1 的桌面 App URL 解析，保留 index.html 的基准 URL 特例。
/// 外部页面不能在这里成为受信任的主窗口。
fn expected_main_url(config: &Config, window: &WindowConfig, dev: bool) -> Result<Url, SafeError> {
    let WebviewUrl::App(path) = &window.url else {
        return Err(error("FORBIDDEN"));
    };
    let custom = if cfg!(any(windows, target_os = "android")) {
        if window.use_https_scheme {
            "https://tauri.localhost"
        } else {
            "http://tauri.localhost"
        }
    } else {
        "tauri://localhost"
    };
    let mut base = if dev {
        config.build.dev_url.clone()
    } else {
        None
    };
    if base.is_none() {
        if let Some(FrontendDist::Url(url)) = &config.build.frontend_dist {
            base = Some(url.clone());
        }
    }
    let base = base.unwrap_or_else(|| custom.parse().expect("fixed local URL"));
    if path.to_str() == Some("index.html") {
        Ok(base)
    } else {
        base.join(&path.to_string_lossy())
            .map_err(|_| error("FORBIDDEN"))
    }
}

/// Called only after trusted native document admission. Parse errors never echo supplied values.
fn decode_projection<T: serde::de::DeserializeOwned>(
    body: &InvokeBody,
    limit: usize,
) -> Result<T, SafeError> {
    let InvokeBody::Raw(bytes) = body else {
        return Err(error("RAW_BODY_REQUIRED"));
    };
    if bytes.len() > limit {
        return Err(error("REQUEST_TOO_LARGE"));
    }
    serde_json::from_slice(bytes).map_err(|_| error("INVALID_REQUEST"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn d11_startup_config_preserved_001() {
        let mut config: Config = serde_json::from_value(serde_json::json!({"identifier":"d11.test","app":{"windows":[{"label":"main","width":987,"title":"same"},{"label":"peer"}]}})).unwrap();
        let original = serde_json::to_value(&config.app.windows[0]).unwrap();
        let main = take_main_config(&mut config).unwrap();
        assert_eq!(serde_json::to_value(main).unwrap(), original);
        assert!(!config.app.windows[0].create);
        assert!(config.app.windows[1].create);
    }
    #[test]
    fn d11_startup_desktop_url_parity_002() {
        let mut config: Config = serde_json::from_value(serde_json::json!({"identifier":"d11.test","build":{"devUrl":"http://localhost:1420/sub/"}})).unwrap();
        let mut window = WindowConfig::default();
        assert_eq!(
            expected_main_url(&config, &window, true).unwrap().as_str(),
            "http://localhost:1420/sub/"
        );
        window.url = WebviewUrl::App("probe.html".into());
        assert_eq!(
            expected_main_url(&config, &window, true).unwrap().as_str(),
            "http://localhost:1420/sub/probe.html"
        );
        config.build.dev_url = None;
        assert!(expected_main_url(&config, &window, false)
            .unwrap()
            .as_str()
            .ends_with("localhost/probe.html"));
        window.url = WebviewUrl::External("https://example.com/".parse().unwrap());
        assert_eq!(
            expected_main_url(&config, &window, false).unwrap_err().code,
            "FORBIDDEN"
        );
    }
}

// 与原 admit_run_key 共用同一严格 DTO；测试不复制另一套较宽解析器。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativeRunQuery {
    run_id: String,
    generation: u32,
}

#[cfg(test)]
#[test]
#[allow(non_snake_case)]
fn RemoteHost_RunQueryRejectsAuthorityFields_001() {
    let valid = serde_json::json!({"runId":"original","generation":1});
    assert!(serde_json::from_value::<NativeRunQuery>(valid.clone()).is_ok());
    for field in [
        "approved",
        "cap",
        "profile",
        "caller",
        "activation",
        "scope",
        "session",
        "run",
    ] {
        let mut forged = valid.clone();
        forged[field] = serde_json::json!(true);
        assert!(
            serde_json::from_value::<NativeRunQuery>(forged).is_err(),
            "{field}"
        );
    }
    assert!(
        serde_json::from_str::<NativeRunQuery>(r#"{"runId":"a","runId":"b","generation":1}"#)
            .is_err()
    );
    assert!(serde_json::from_str::<NativeRunQuery>(r#"{"runId":"a","generation":"1"}"#).is_err());
}

#[cfg(all(feature = "remote-host", windows))]
impl NativeRuntime {
    pub(crate) fn prepare_unattended_next(
        &self,
        session: &Arc<crate::remote_host::delegated::DelegatedSession>,
        current: &crate::remote_unattended::capability::VerifiedBinding,
    ) -> Result<
        (
            Arc<crate::remote_host_network::delegated::SocketCustody>,
            crate::remote_host::delegated::DelegatedSocketStart,
        ),
        SafeError,
    > {
        session.prepare_next(
            current,
            self.supervisor
                .as_ref()
                .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?,
        )
    }
}
