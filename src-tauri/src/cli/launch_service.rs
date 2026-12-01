//! Application-owned launch composition. No wire caller may install a supervisor.
#![allow(dead_code)]
use super::environment::EnvMap;
use super::invocation::build_invocation;
use super::launch::LaunchCoordinator;
use super::opencode_prepare::ApiFlavor;
use super::output_route::OutputRoute;
use super::profiles::{error, Override};
use super::routed_launch::RoutedResource;
use super::run_registry::{LaunchPhase, LaunchStatus, RunKey, RunRegistry};
use super::snapshot::{freeze_launch, CallerIdentity, FreezeContext, LaunchSnapshot};
use super::storage::WorkspaceRepository;
use super::types::{CliKind, LaunchAction, LaunchRequest, SafeError};
use crate::platform::launch::resolve_process;
use crate::platform::owned_pty::OwnedPty;
use crate::terminal_transport::OutputFrame;
use crate::version_history::maintenance::{PreparingStart, RuntimeKind};
use parking_lot::{Condvar, Mutex, RwLock, RwLockReadGuard};
use portable_pty::PtySize;
use std::cell::{Cell, RefCell};
use std::io::{self, Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) struct FrozenPty {
    #[cfg(feature = "remote-host")]
    pub(crate) native_stream:
        std::sync::OnceLock<std::sync::Weak<crate::terminal_transport::TerminalStream>>,
    #[cfg(feature = "remote-host")]
    native_input: std::sync::OnceLock<cc_desk_remote_host::native_host::NativeLocalInput>,
    pub(crate) pty: Arc<OwnedPty>,
    #[cfg(all(windows, feature = "remote-host"))]
    pub(crate) managed_job: Option<Arc<crate::platform::owned_job_launch::ManagedJob>>,
    pub(crate) snapshot: Arc<LaunchSnapshot>,
    #[cfg(all(windows, feature = "remote-observer"))]
    pub(crate) catalogue_opencode_identity: Option<Arc<OpencodeCatalogueIdentity>>,
    #[cfg(all(windows, feature = "remote-observer"))]
    pub(crate) catalogue_claude_identity: Option<Arc<ClaudeCatalogueIdentity>>,
    pub(crate) observer: Option<crate::observer_registry::ObserverLease>,
    pub(crate) observer_failure: Option<&'static str>,
    #[cfg(all(windows, feature = "remote-observer"))]
    codex_catalogue_identity:
        Option<Arc<crate::version_history::codex_archive_admission::CodexOwnerIdentity>>,
}
pub(crate) type NativeRun = RoutedResource<FrozenPty, OutputRoute<OutputFrame>>;
struct OpencodePreparation {
    owner: CallerIdentity,
    request: LaunchRequest,
    result: Mutex<Option<Result<String, SafeError>>>,
    #[cfg(all(windows, feature = "remote-observer"))]
    catalogue_source: Mutex<Option<super::source_provenance::SourceProvenance>>,
    settled: Condvar,
}

/// 路径和 API 代次只属于本次已完成且通过来源校验的探测。
#[cfg(all(windows, feature = "remote-observer"))]
pub(crate) struct OpencodeCatalogueIdentity {
    pub(crate) native_session_id: String,
    source: super::native_projection::scoped_fs::Root,
    project: super::native_projection::scoped_fs::Root,
}
#[cfg(all(windows, feature = "remote-observer"))]
impl OpencodeCatalogueIdentity {
    pub(crate) fn current_keys(&self) -> Option<(&str, &str)> {
        self.source.source_current().ok()?;
        self.project.source_current().ok()?;
        Some((self.source.key(), self.project.key()))
    }
}
#[cfg(all(windows, feature = "remote-observer"))]
fn prepared_opencode_matches(original: &LaunchRequest, actual: &LaunchRequest, id: &str) -> bool {
    if original.cli != CliKind::Opencode
        || original.action != LaunchAction::New
        || !original.extra_args.is_empty()
        || !matches!(&actual.action, LaunchAction::ResumeId {native_session_id} if native_session_id == id)
    {
        return false;
    }
    let mut expected = original.clone();
    expected.action = actual.action.clone();
    // The connected terminal, rather than the prepare call, owns viewport size.
    expected.cols = actual.cols;
    expected.rows = actual.rows;
    &expected == actual
}

#[cfg(all(windows, feature = "remote-observer"))]
pub(crate) struct ClaudeCatalogueIdentity {
    expected: uuid::Uuid,
    cwd: String,
    resume: bool,
    project: super::native_projection::scoped_fs::Root,
    state: std::sync::atomic::AtomicU8,
}
#[cfg(all(windows, feature = "remote-observer"))]
impl ClaudeCatalogueIdentity {
    fn new(expected: uuid::Uuid, cwd: &str) -> Option<Self> {
        Self::for_launch(expected, cwd, false)
    }

    fn for_launch(expected: uuid::Uuid, cwd: &str, resume: bool) -> Option<Self> {
        Some(Self {
            expected,
            cwd: cwd.to_owned(),
            resume,
            project: super::native_projection::scoped_fs::Root::open(std::path::Path::new(cwd))
                .ok()?,
            state: Default::default(),
        })
    }

    const PENDING: u8 = 0;
    const CONFIRMED: u8 = 1;
    const RETIRED: u8 = 2;

    // 仅处理原运行已认证的 hook 元数据，不打开 hook 提供的路径。
    pub(crate) fn observe(&self, event: &serde_json::Value) {
        use std::sync::atomic::Ordering::{AcqRel, Acquire, Release};
        let cwd = event["cwd"]
            .as_str()
            .filter(|cwd| !cwd.is_empty())
            .map(|cwd| std::path::Path::new(cwd) == std::path::Path::new(&self.cwd));
        let id = event["session_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(|id| uuid::Uuid::parse_str(id).is_ok_and(|parsed| parsed == self.expected));
        if cwd == Some(false) || id == Some(false) {
            // 身份一旦冲突，后续迟到的旧事件不可重新启用此绑定。
            self.state.store(Self::RETIRED, Release);
        } else if cwd == Some(true)
            && event["hook_event_name"] == "SessionStart"
            && event["source"] == if self.resume { "resume" } else { "startup" }
            && event["session_id"].as_str() == Some(self.expected.to_string().as_str())
        {
            let _ = self
                .state
                .compare_exchange(Self::PENDING, Self::CONFIRMED, AcqRel, Acquire);
        }
    }

    pub(crate) fn is_current(&self) -> bool {
        self.state.load(std::sync::atomic::Ordering::Acquire) == Self::CONFIRMED
    }

    pub(crate) fn current(&self) -> Option<(uuid::Uuid, &str)> {
        if !self.is_current() {
            return None;
        }
        self.project.source_current().ok()?;
        self.is_current()
            .then(|| (self.expected, self.project.key()))
    }
}

#[cfg(all(windows, feature = "remote-observer"))]
fn claude_catalogue_seed(action: &LaunchAction) -> Option<(uuid::Uuid, bool)> {
    match action {
        LaunchAction::New => Some((uuid::Uuid::new_v4(), false)),
        LaunchAction::ResumeId { native_session_id } => uuid::Uuid::parse_str(native_session_id)
            .ok()
            .map(|id| (id, true)),
        _ => None,
    }
}

struct OpencodeDatabaseProbe {
    output: String,
    flavor: ApiFlavor,
}

impl std::fmt::Debug for OpencodeDatabaseProbe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OpencodeDatabaseProbe(<redacted>)")
    }
}

/// D14/D15 supply a backend consumer. It must retain/reap its owned run and
/// implement bounded output/drain policy. This interface is never deserialized.
pub(crate) trait RunSupervisor: Send + Sync {
    fn adopt(
        &self,
        registry: Arc<RunRegistry<NativeRun>>,
        run: &RunKey,
        resource: Arc<NativeRun>,
    ) -> Result<(), SafeError>;
}

#[derive(Default)]
struct CommandOwners {
    active: Mutex<usize>,
    settled: Condvar,
    threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
    thread_failed: std::sync::atomic::AtomicBool,
    #[cfg(test)]
    fail_next_thread_spawn: std::sync::atomic::AtomicBool,
}

struct CommandOwner {
    owners: Arc<CommandOwners>,
    settled: bool,
}
#[cfg(feature = "remote-host")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CommandShutdownObservation {
    Pending,
    Unknown,
    Joined,
}
impl CommandOwners {
    fn thread_not_created(&self) -> SafeError {
        // Builder::spawn returned without a thread. Outer callers have not
        // created a child; a nested drain caller separately marks its real PTY
        // ownership Unknown. Do not poison an effect-free outer rejection.
        error("COMMAND_THREAD_NOT_CREATED")
    }
    fn join_finished(&self, threads: &mut Vec<std::thread::JoinHandle<()>>) {
        let mut index = 0;
        while index < threads.len() {
            if threads[index].is_finished() {
                if threads.swap_remove(index).join().is_err() {
                    self.thread_failed
                        .store(true, std::sync::atomic::Ordering::Release);
                }
            } else {
                index += 1;
            }
        }
    }
    fn spawn_admitted(
        &self,
        shutdown: &RwLockReadGuard<'_, bool>,
        name: &str,
        work: impl FnOnce() + Send + 'static,
    ) -> Result<(), SafeError> {
        if **shutdown {
            return Err(error("RUN_SUPERVISOR_STOPPING"));
        }
        // The original shutdown read guard and this stock lock cover creation
        // through publication. No observer can see an unregistered live task.
        let mut threads = self.threads.lock();
        self.join_finished(&mut threads);
        if threads.len() >= 4096 {
            return Err(error("REGISTRY_CAPACITY"));
        }
        #[cfg(test)]
        if self
            .fail_next_thread_spawn
            .swap(false, std::sync::atomic::Ordering::AcqRel)
        {
            drop(work);
            return Err(self.thread_not_created());
        }
        match std::thread::Builder::new().name(name.into()).spawn(work) {
            Ok(worker) => {
                threads.push(worker);
                Ok(())
            }
            Err(_) => Err(self.thread_not_created()),
        }
    }
    fn register(self: &Arc<Self>) -> Result<CommandOwner, SafeError> {
        let mut active = self.active.lock();
        // 与 launch receipt 同量级的硬上限，关闭等待不维护无界 owner 清单。
        if *active >= 4096 {
            return Err(error("REGISTRY_CAPACITY"));
        }
        *active += 1;
        Ok(CommandOwner {
            owners: self.clone(),
            settled: false,
        })
    }
}
impl Drop for CommandOwner {
    fn drop(&mut self) {
        // 只有真实 reap 或已证实未创建 child 才解除；panic/未知状态继续阻止清静证明。
        if self.settled {
            *self.owners.active.lock() -= 1;
            self.owners.settled.notify_all();
        }
    }
}

#[path = "diagnostic_versions.rs"]
pub(crate) mod diagnostic_versions;

pub(crate) struct LaunchService {
    version_probes: diagnostic_versions::Probes,
    coordinator: LaunchCoordinator<NativeRun>,
    repository: WorkspaceRepository,
    inherited: Option<EnvMap>,
    supervisor: Option<Arc<dyn RunSupervisor>>,
    observer: Option<Arc<crate::observer_host::ObserverHost>>,
    shutting_down: Arc<RwLock<bool>>,
    command_owners: Arc<CommandOwners>,
    opencode_preparations: Mutex<Vec<Arc<OpencodePreparation>>>,
    /// 已决议的 opencode db 路径查询 argv，按 (profile_id, revision) 记忆：
    /// v1 上每次 scope/rename 都会先问 v2 再问 v1（两次子进程），记忆后固定
    /// 走已知 argv；profile 修订变化即自然失效。
    opencode_probe_argv: Mutex<std::collections::HashMap<(String, String), ApiFlavor>>,
}
impl LaunchService {
    #[cfg(windows)]
    pub(crate) fn set_opencode_archive(
        self: &Arc<Self>,
        caller: &CallerIdentity,
        request: &super::opencode_archive::Request,
        authority: super::native_projection::registry::SessionAuthority,
        pinned: super::opencode_archive::PinnedSource,
        fence: Option<super::native_rename::RenameFence>,
    ) -> Result<(), SafeError> {
        let expires = Instant::now() + Duration::from_secs(35);
        let service = self.clone();
        let caller = caller.clone();
        let request = request.clone();
        // OS 收口未知不无限阻塞 IPC；真正 owner 在后台继续持有来源/冻结和子进程。
        super::opencode_archive::owned(Duration::from_secs(35), move || {
            service.set_opencode_archive_owned(&caller, &request, authority, pinned, expires, fence)
        })
    }
    #[cfg(windows)]
    fn set_opencode_archive_owned(
        &self,
        caller: &CallerIdentity,
        request: &super::opencode_archive::Request,
        authority: super::native_projection::registry::SessionAuthority,
        pinned: super::opencode_archive::PinnedSource,
        expires: Instant,
        fence: Option<super::native_rename::RenameFence>,
    ) -> Result<(), SafeError> {
        {
            if let Some(check) = &fence {
                check()?;
            }
            self.registry().check_caller(caller)?;
            let profile = self.repository.get_profile(&request.source.profile_id)?;
            if profile.revision != request.source.profile_revision {
                return Err(error("SCOPE_STALE"));
            }
            let legacy =
                profile.read_legacy(&self.repository.metadata_directory().join("config.json"))?;
            let environment = super::environment::build_environment(
                &self.inherited_environment()?,
                &EnvMap::new(),
                &profile,
                legacy.as_ref(),
                None,
            )?;
            if Instant::now() >= expires {
                return Err(error("ARCHIVE_SOURCE_UNAVAILABLE"));
            }
            let (frozen, mut admission) = self.repository.admission().begin_metadata()?;
            // 后台线程是本次工作 owner；IPC 取消或超时不释放该同步工作。
            let result = (|| {
                let mut prepared = super::opencode_archive::Prepared::new(&environment, pinned)?;
                let shutdown = self.shutting_down.read();
                if *shutdown {
                    return Err(error("RUN_SUPERVISOR_STOPPING"));
                }
                authority.current()?;
                let job = super::opencode_prepare::server_job::Job::new()
                    .map_err(|_| error("SDK_HELPER_UNAVAILABLE"))?;
                let mut owner = self.command_owners.register()?;
                let ticket = admission.begin_creation();
                let mut child = match self
                    .registry()
                    .with_current_caller(caller, || prepared.command.spawn())
                {
                    Ok(Ok(child)) => child,
                    failed => {
                        ticket.no_child_created();
                        owner.settled = true;
                        return Err(match failed {
                            Err(failure) => failure,
                            _ => error("NODE_RUNTIME_UNAVAILABLE"),
                        });
                    }
                };
                let ticket = ticket.child_created();
                let assigned = job.assign_and_resume(&child).is_ok();
                drop(shutdown);
                let deadline = Instant::now() + Duration::from_secs(35);
                let result = if assigned {
                    catch_unwind(AssertUnwindSafe(|| {
                        prepared.process(
                            &mut child,
                            &authority.native_id,
                            &authority.cwd,
                            request.archived,
                            &|| {
                                super::opencode_archive::before_deadline(expires, || {
                                    if let Some(check) = &fence {
                                        check()?;
                                    }
                                    if *self.shutting_down.read() {
                                        return Err(error("RUN_SUPERVISOR_STOPPING"));
                                    }
                                    self.registry().check_caller(caller)?;
                                    authority.current()
                                })
                            },
                        )
                    }))
                    .unwrap_or_else(|_| Err(error("ARCHIVE_OUTCOME_UNKNOWN")))
                } else {
                    Err(error("SDK_HELPER_UNAVAILABLE"))
                };
                let mut reaped = false;
                loop {
                    if !reaped {
                        if let Ok(Some(_)) = child.try_wait() {
                            reaped = true;
                        }
                    }
                    if reaped && job.is_empty().unwrap_or(false) {
                        ticket.reaped();
                        owner.settled = true;
                        return result;
                    }
                    if result.is_err() || Instant::now() >= deadline || *self.shutting_down.read() {
                        let _ = job.terminate();
                        let _ = child.kill();
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
            })();
            drop(admission);
            // 未能确认直接子进程及 Job 全部退出时绝不走到这里。
            frozen
                .release_review()
                .map_err(|_| error("ARCHIVE_OUTCOME_UNKNOWN"))?;
            result
        }
    }
    pub(crate) fn delete_metadata(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        authority: super::native_projection::registry::SessionAuthority,
        active: Arc<std::sync::atomic::AtomicBool>,
        outcome: super::native_delete::OwnerOutcome,
        trace: Option<super::activity_diagnostics::Trace>,
    ) -> Result<(), SafeError> {
        // 此准备段只冻结和验证输入，尚未创建原生进程，失败不能误报已发送删除。
        let (spec, frozen, mut admission) = (|| -> Result<_, SafeError> {
            self.registry().check_caller(caller)?;
            let profile = self.repository.get_profile(&request.profile_id)?;
            let legacy =
                profile.read_legacy(&self.repository.metadata_directory().join("config.json"))?;
            let inherited = self.inherited_environment()?;
            let snapshot = freeze_launch(
                request,
                &profile,
                caller,
                &FreezeContext {
                    inherited: &inherited,
                    terminal: &EnvMap::new(),
                    legacy: legacy.as_ref(),
                    observer: None,
                },
            )?;
            // 元数据助手拒绝可能覆盖原生根或运行模式的 profile 参数。
            if matches!(&profile.default_args, super::profiles::Override::Set(args) if !args.is_empty())
                || !snapshot.default_args().is_empty()
                || snapshot
                    .legacy_default_args()
                    .is_some_and(|args| !args.is_empty())
            {
                return Err(error("DELETE_ARGUMENTS_UNSUPPORTED"));
            }
            let selected =
                super::native_projection::selection::locations(request.cli, snapshot.environment())
                    .map_err(error)?;
            if selected.root != authority.root_path()
                || selected.open_root(CliKind::Codex).map_err(error)?.key() != authority.root_key()
            {
                return Err(error("SCOPE_STALE"));
            }
            let spec = resolve_process(&build_invocation(request, &snapshot)?)?;
            let (frozen, admission) = self.repository.admission().begin_metadata()?;
            Ok((spec, frozen, admission))
        })()
        .map_err(super::native_delete::pre_dispatch_failure)?;
        let frozen = Arc::new(Mutex::new(Some(frozen)));
        let worker_frozen = frozen.clone();
        let registry = self.registry().clone();
        let caller = caller.clone();
        let shutting_down = self.shutting_down.clone();
        let owners = self.command_owners.clone();
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        let worker = move || {
            let mut delete_write_started = false;
            let mut run = || -> Result<(), SafeError> {
                let shutdown = shutting_down.read();
                if *shutdown {
                    return Err(error("RUN_SUPERVISOR_STOPPING"));
                }
                registry.check_caller(&caller)?;
                authority.current()?;
                let mut command = spec.metadata_command()?;
                #[cfg(windows)]
                let job = super::opencode_prepare::server_job::Job::new()?;
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    command.creation_flags(0x08000000 | 0x4);
                }
                let mut owner = owners.register()?;
                let deadline = Instant::now() + Duration::from_secs(30);
                let ticket = admission.begin_creation();
                let mut child = match registry.with_current_caller(&caller, || command.spawn()) {
                    Ok(Ok(child)) => child,
                    Ok(Err(_)) => {
                        ticket.no_child_created();
                        owner.settled = true;
                        return Err(error("PROCESS_START_FAILED"));
                    }
                    Err(failure) => {
                        ticket.no_child_created();
                        owner.settled = true;
                        return Err(failure);
                    }
                };
                let ticket = ticket.child_created();
                #[cfg(windows)]
                let assigned = job.assign_and_resume(&child).is_ok();
                #[cfg(not(windows))]
                let assigned = true;
                drop(shutdown);
                let result = if assigned {
                    catch_unwind(AssertUnwindSafe(|| {
                        let current = || {
                            if *shutting_down.read() {
                                return Err(error("RUN_SUPERVISOR_STOPPING"));
                            }
                            registry.check_caller(&caller)?;
                            authority.current()
                        };
                        super::activity_diagnostics::observe(
                            trace.as_ref(),
                            super::activity_diagnostics::Stage::Provider,
                            || {
                                super::native_delete::process(
                                    &mut child,
                                    &authority,
                                    &current,
                                    &mut delete_write_started,
                                )
                            },
                        )
                    }))
                    .unwrap_or_else(|_| Err(error("DELETE_OUTCOME_UNKNOWN")))
                } else {
                    Err(error("DELETE_UNAVAILABLE"))
                };
                let mut root_reaped = false;
                loop {
                    if !root_reaped {
                        if let Ok(Some(_)) = child.try_wait() {
                            root_reaped = true;
                        }
                    }
                    #[cfg(windows)]
                    let group_reaped = job.is_empty().unwrap_or(false);
                    #[cfg(not(windows))]
                    let group_reaped = root_reaped;
                    if root_reaped && group_reaped {
                        ticket.reaped();
                        owner.settled = true;
                        return result;
                    }
                    // RPC 收口会关闭 stdin，先允许官方助手按 EOF 正常退出。
                    // 失败或总时限到期才终止本次 Job；整个进程组清空前继续保留所有权。
                    if result.is_err() || Instant::now() >= deadline || *shutting_down.read() {
                        #[cfg(windows)]
                        let _ = job.terminate();
                        let _ = child.kill();
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
            };
            let result = run().map_err(|failure| {
                if !delete_write_started {
                    super::native_delete::pre_dispatch_failure(failure)
                } else {
                    failure
                }
            });
            // 准备票据可证明尚未创建进程；已创建时只在整个 Job 收口后释放。
            drop(admission);
            let released = worker_frozen
                .lock()
                .take()
                .ok_or_else(|| error("DELETE_UNAVAILABLE"))
                .and_then(|frozen| frozen.release_review());
            let result = result.and(released);
            if let Ok(mut stored) = outcome.lock() {
                *stored = Some(result.clone());
            }
            active.store(false, std::sync::atomic::Ordering::Release);
            let _ = sender.send(result);
        };
        // 工作线程创建失败明确发生在 spawn 前，丢弃的准备票据没有子进程。
        if std::thread::Builder::new()
            .name("native-delete-owner".into())
            .spawn(worker)
            .is_err()
        {
            if let Some(frozen) = frozen.lock().take() {
                frozen
                    .release_review()
                    .map_err(super::native_delete::pre_dispatch_failure)?;
            }
            return Err(error("DELETE_PREPARE_FAILED"));
        }
        receiver
            .recv_timeout(Duration::from_secs(35))
            .map_err(|_| error("DELETE_OWNER_PENDING"))?
    }
    pub(crate) fn archive_metadata(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        authority: super::native_projection::registry::SessionAuthority,
        trace: Option<super::activity_diagnostics::Trace>,
        fence: Option<super::native_rename::RenameFence>,
    ) -> Result<(), SafeError> {
        // 此准备段只冻结和验证输入，尚未创建原生进程，失败不能误报已发送归档。
        if let Some(check) = &fence {
            check()?;
        }
        let (spec, frozen, mut admission, archive_owners) = (|| -> Result<_, SafeError> {
            self.registry().check_caller(caller)?;
            let profile = self.repository.get_profile(&request.profile_id)?;
            let legacy =
                profile.read_legacy(&self.repository.metadata_directory().join("config.json"))?;
            let inherited = self.inherited_environment()?;
            let snapshot = freeze_launch(
                request,
                &profile,
                caller,
                &FreezeContext {
                    inherited: &inherited,
                    terminal: &EnvMap::new(),
                    legacy: legacy.as_ref(),
                    observer: None,
                },
            )?;
            // 元数据助手拒绝可能覆盖原生根或运行模式的 profile 参数。
            if matches!(&profile.default_args, super::profiles::Override::Set(args) if !args.is_empty())
                || !snapshot.default_args().is_empty()
                || snapshot
                    .legacy_default_args()
                    .is_some_and(|args| !args.is_empty())
            {
                return Err(error("ARCHIVE_ARGUMENTS_UNSUPPORTED"));
            }
            let selected =
                super::native_projection::selection::locations(request.cli, snapshot.environment())
                    .map_err(error)?;
            if selected.root != authority.root_path()
                || selected.open_root(CliKind::Codex).map_err(error)?.key() != authority.root_key()
            {
                return Err(error("SCOPE_STALE"));
            }
            let spec = resolve_process(&build_invocation(request, &snapshot)?)?;
            let target =
                uuid::Uuid::parse_str(&authority.native_id).map_err(|_| error("SOURCE_INVALID"))?;
            let (frozen, admission, owners) = self
                .repository
                .admission()
                .begin_codex_archive_for(target)
                .map_err(|_| error("ARCHIVE_BUSY"))?;
            Ok((spec, frozen, admission, owners))
        })()?;
        let frozen = Arc::new(Mutex::new(Some(frozen)));
        let worker_frozen = frozen.clone();
        let registry = self.registry().clone();
        let caller = caller.clone();
        let shutting_down = self.shutting_down.clone();
        let owners = self.command_owners.clone();
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        let worker = move || {
            let mut run = || -> Result<(), SafeError> {
                let shutdown = shutting_down.read();
                if *shutdown {
                    return Err(error("RUN_SUPERVISOR_STOPPING"));
                }
                if let Some(check) = &fence {
                    check()?;
                }
                registry.check_caller(&caller)?;
                authority.current()?;
                let mut command = spec.metadata_command()?;
                #[cfg(windows)]
                let job = super::opencode_prepare::server_job::Job::new()?;
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    command.creation_flags(0x08000000 | 0x4);
                }
                let mut owner = owners.register()?;
                let deadline = Instant::now() + Duration::from_secs(30);
                let ticket = admission.begin_creation();
                let mut child = match registry.with_current_caller(&caller, || command.spawn()) {
                    Ok(Ok(child)) => child,
                    Ok(Err(_)) => {
                        ticket.no_child_created();
                        owner.settled = true;
                        return Err(error("PROCESS_START_FAILED"));
                    }
                    Err(failure) => {
                        ticket.no_child_created();
                        owner.settled = true;
                        return Err(failure);
                    }
                };
                let ticket = ticket.child_created();
                #[cfg(windows)]
                let assigned = job.assign_and_resume(&child).is_ok();
                #[cfg(not(windows))]
                let assigned = true;
                drop(shutdown);
                let result = if assigned {
                    catch_unwind(AssertUnwindSafe(|| {
                        let current = || {
                            if *shutting_down.read() {
                                return Err(error("RUN_SUPERVISOR_STOPPING"));
                            }
                            if let Some(check) = &fence {
                                check()?;
                            }
                            registry.check_caller(&caller)?;
                            authority.current()?;
                            archive_owners.current()
                        };
                        super::activity_diagnostics::observe(
                            trace.as_ref(),
                            super::activity_diagnostics::Stage::Provider,
                            || {
                                super::native_archive::process(
                                    &mut child,
                                    &authority,
                                    &archive_owners,
                                    &current,
                                )
                            },
                        )
                    }))
                    .unwrap_or_else(|_| Err(error("ARCHIVE_OUTCOME_UNKNOWN")))
                } else {
                    Err(error("ARCHIVE_UNAVAILABLE"))
                };
                // RPC 已完成后只留短暂 EOF 宽限，不为不主动退出的助手再等满 RPC 时限。
                let shutdown_deadline = deadline.min(Instant::now() + Duration::from_secs(2));
                let mut root_reaped = false;
                loop {
                    if !root_reaped {
                        if let Ok(Some(_)) = child.try_wait() {
                            root_reaped = true;
                        }
                    }
                    #[cfg(windows)]
                    let group_reaped = job.is_empty().unwrap_or(false);
                    #[cfg(not(windows))]
                    let group_reaped = root_reaped;
                    if root_reaped && group_reaped {
                        ticket.reaped();
                        owner.settled = true;
                        return result.and(
                            archive_owners
                                .current()
                                .map_err(|_| error("ARCHIVE_OUTCOME_UNKNOWN")),
                        );
                    }
                    // RPC 收口会关闭 stdin，先允许官方助手按 EOF 正常退出。
                    // 失败或总时限到期才终止本次 Job；整个进程组清空前继续保留所有权。
                    if result.is_err()
                        || Instant::now() >= shutdown_deadline
                        || *shutting_down.read()
                    {
                        #[cfg(windows)]
                        let _ = job.terminate();
                        let _ = child.kill();
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
            };
            let result = run();
            // 准备票据可证明尚未创建进程；已创建时只在整个 Job 收口后释放。
            drop(admission);
            let released = worker_frozen
                .lock()
                .take()
                .ok_or_else(|| error("ARCHIVE_UNAVAILABLE"))
                .and_then(|frozen| frozen.release_review());
            let result = result.and(released.map_err(|_| error("ARCHIVE_OUTCOME_UNKNOWN")));
            let _ = sender.send(result);
        };
        // 工作线程创建失败明确发生在 spawn 前，丢弃的准备票据没有子进程。
        if std::thread::Builder::new()
            .name("native-archive-owner".into())
            .spawn(worker)
            .is_err()
        {
            if let Some(frozen) = frozen.lock().take() {
                frozen.release_review()?;
            }
            return Err(error("ARCHIVE_PREPARE_FAILED"));
        }
        receiver
            .recv_timeout(Duration::from_secs(35))
            .map_err(|_| error("ARCHIVE_OUTCOME_UNKNOWN"))?
    }
    #[cfg(test)]
    pub(crate) fn rename_metadata(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        authority: super::native_projection::registry::RenameAuthority,
        title: String,
    ) -> Result<(), SafeError> {
        self.rename_metadata_observed(caller, request, authority, title, None)
    }

    pub(crate) fn rename_metadata_observed(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        authority: super::native_projection::registry::RenameAuthority,
        title: String,
        trace: Option<super::activity_diagnostics::Trace>,
    ) -> Result<(), SafeError> {
        self.rename_metadata_guarded(caller, request, authority, title, trace, None)
    }

    pub(crate) fn rename_metadata_guarded(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        authority: super::native_projection::registry::RenameAuthority,
        title: String,
        trace: Option<super::activity_diagnostics::Trace>,
        fence: Option<super::native_rename::RenameFence>,
    ) -> Result<(), SafeError> {
        if let Some(check) = &fence {
            check()?;
        }
        self.registry().check_caller(caller)?;
        let profile = self.repository.get_profile(&request.profile_id)?;
        let legacy =
            profile.read_legacy(&self.repository.metadata_directory().join("config.json"))?;
        let inherited = self.inherited_environment()?;
        let snapshot = freeze_launch(
            request,
            &profile,
            caller,
            &FreezeContext {
                inherited: &inherited,
                terminal: &EnvMap::new(),
                legacy: legacy.as_ref(),
                observer: None,
            },
        )?;
        let selected =
            super::native_projection::selection::locations(request.cli, snapshot.environment())
                .map_err(error)?;
        if selected.root != authority.root_path() {
            return Err(error("SCOPE_STALE"));
        }
        if request.cli == CliKind::Opencode {
            let selected = if selected.sqlite_file.is_some() {
                selected
            } else {
                let path = self.probe_opencode_database(
                    caller,
                    &profile,
                    std::path::Path::new(&request.launch_cwd),
                    snapshot.environment(),
                )?;
                selected.with_probed_database(&path).map_err(error)?
            };
            if selected.open_root(CliKind::Opencode).map_err(error)?.key() != authority.root_key() {
                return Err(error("SCOPE_STALE"));
            }
            let port = super::opencode_prepare::select_port()?;
            let mut server_request = request.clone();
            server_request.action = LaunchAction::Raw {
                argv: vec![
                    "serve".into(),
                    "--hostname".into(),
                    "127.0.0.1".into(),
                    "--port".into(),
                    port.to_string(),
                ],
            };
            let server_snapshot = freeze_launch(
                &server_request,
                &profile,
                caller,
                &FreezeContext {
                    inherited: &inherited,
                    terminal: &EnvMap::new(),
                    legacy: legacy.as_ref(),
                    observer: None,
                },
            )?;
            let spec = resolve_process(&build_invocation(&server_request, &server_snapshot)?)?;
            let current = || {
                if *self.shutting_down.read() {
                    return Err(error("RUN_SUPERVISOR_STOPPING"));
                }
                if let Some(check) = &fence {
                    check()?;
                }
                self.registry().check_caller(caller)?;
                authority.verify_opencode_source()
            };
            current()?;
            let (admission, mut owner) = self.admit_owned_command()?;
            let result = super::activity_diagnostics::observe(
                trace.as_ref(),
                super::activity_diagnostics::Stage::Provider,
                || {
                    super::opencode_prepare::rename_session(
                        &spec, port, admission, &authority, &title, &current,
                    )
                },
            );
            owner.settled = true;
            return result;
        }
        let private = if request.cli == super::types::CliKind::Claude {
            Some(authority.prepare_claude()?)
        } else {
            None
        };
        let claude_command = if let Some(namespace) = &private {
            let bridge = namespace
                .install_bridge(super::native_rename::claude::embedded_bridge())
                .map_err(error)?;
            Some(super::native_rename::claude::command(
                snapshot.environment(),
                &bridge,
                &namespace.path,
            )?)
        } else {
            None
        };
        let spec = if claude_command.is_none() {
            Some(resolve_process(&build_invocation(request, &snapshot)?)?)
        } else {
            None
        };
        let mut admission = self.admit_start()?;
        let registry = self.registry().clone();
        let caller = caller.clone();
        let shutting_down = self.shutting_down.clone();
        let owners = self.command_owners.clone();
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        // 先建立独立 owner，再创建 child；IPC 取消不释放进程或维护 admission。
        let command_admission = self.shutting_down.read();
        self.command_owners
            .spawn_admitted(&command_admission, "native-rename-owner", move || {
                let run = || -> Result<(), SafeError> {
                    let shutdown = shutting_down.read();
                    if *shutdown {
                        return Err(error("RUN_SUPERVISOR_STOPPING"));
                    }
                    if let Some(check) = &fence {
                        check()?;
                    }
                    registry.check_caller(&caller)?;
                    authority.current()?;
                    let mut command = if let Some(command) = claude_command {
                        command
                    } else {
                        spec.ok_or_else(|| error("RENAME_FAILED"))?
                            .metadata_command()?
                    };
                    let mut owner = owners.register()?;
                    let ticket = admission.begin_creation();
                    let mut child = match command.spawn() {
                        Ok(child) => child,
                        Err(_) => {
                            ticket.no_child_created();
                            drop(private);
                            owner.settled = true;
                            return Err(error("RENAME_FAILED"));
                        }
                    };
                    let ticket = ticket.child_created();
                    drop(shutdown);
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        let current = || {
                            if *shutting_down.read() {
                                return Err(error("RUN_SUPERVISOR_STOPPING"));
                            }
                            if let Some(check) = &fence {
                                check()?;
                            }
                            registry.check_caller(&caller)
                        };
                        let _namespace = &private;
                        super::activity_diagnostics::observe(
                            trace.as_ref(),
                            super::activity_diagnostics::Stage::Provider,
                            || {
                                if _namespace.is_some() {
                                    super::native_rename::claude::process(
                                        &mut child, &authority, &title, &current,
                                    )
                                } else {
                                    super::native_rename::process(
                                        &mut child, &authority, &title, &current,
                                    )
                                }
                            },
                        )
                    }))
                    .unwrap_or_else(|_| Err(error("RENAME_OUTCOME_UNKNOWN")));
                    // 结果可先回传；只有精确 child 真正 reap 后才释放 admission。
                    let _ = sender.send(result);
                    loop {
                        match child.try_wait() {
                            Ok(Some(_)) => {
                                drop(private);
                                ticket.reaped();
                                owner.settled = true;
                                return Ok(());
                            }
                            Ok(None) | Err(_) => {
                                let _ = child.kill();
                            }
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                };
                if let Err(failure) = run() {
                    let _ = sender.send(Err(failure));
                }
            })
            .map_err(|_| error("RENAME_FAILED"))?;
        drop(command_admission);
        receiver
            .recv()
            .map_err(|_| error("RENAME_OUTCOME_UNKNOWN"))?
    }
    pub(crate) fn new(
        repository: WorkspaceRepository,
        inherited: Option<EnvMap>,
        supervisor: Option<Arc<dyn RunSupervisor>>,
    ) -> Self {
        Self {
            coordinator: LaunchCoordinator::new(4096),
            version_probes: diagnostic_versions::Probes::default(),
            repository,
            inherited,
            supervisor,
            observer: None,
            shutting_down: Arc::new(RwLock::new(false)),
            command_owners: Arc::new(CommandOwners::default()),
            opencode_preparations: Mutex::new(Vec::new()),
            opencode_probe_argv: Mutex::new(std::collections::HashMap::new()),
        }
    }
    pub(crate) fn with_observer(mut self, host: Arc<crate::observer_host::ObserverHost>) -> Self {
        self.observer = Some(host);
        self
    }
    /// Backend-only source admission uses the same workspace and host environment as launch.
    pub(crate) fn repository(&self) -> &WorkspaceRepository {
        &self.repository
    }
    pub(crate) fn inherited_environment(&self) -> Result<EnvMap, SafeError> {
        match &self.inherited {
            Some(environment) => Ok(environment.clone()),
            None => super::environment::capture_environment(),
        }
    }
    pub(crate) fn registry(&self) -> &Arc<RunRegistry<NativeRun>> {
        self.coordinator.registry()
    }
    /// 同一文档与 requestId 的准备只执行一次；未知结果也不能重放 POST。
    pub(crate) fn prepare_opencode_session(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
    ) -> Result<String, SafeError> {
        self.registry().check_caller(caller)?;
        request.validate()?;
        if request.cli != CliKind::Opencode || request.action != LaunchAction::New {
            return Err(error("UNSUPPORTED_ACTION"));
        }
        let (preparation, owns_creation) = {
            let mut preparations = self.opencode_preparations.lock();
            // 未完成项仍拥有潜在副作用；活跃文档的未知结果也不能因容量压力而被重放。
            preparations.retain(|old| {
                old.result.lock().is_none() || self.registry().check_caller(&old.owner).is_ok()
            });
            if let Some(old) = preparations
                .iter()
                .find(|old| old.owner == *caller && old.request.request_id == request.request_id)
            {
                if old.request != *request {
                    return Err(error("LAUNCH_REQUEST_ID_CONFLICT"));
                }
                (old.clone(), false)
            } else {
                if preparations.len() >= 4096 {
                    // 已有收据仍优先；新请求尚未创建，可安全跳过可选准备，保留有界容量。
                    return Err(error("OPENCODE_SESSION_PREPARE_UNAVAILABLE_BEFORE_CREATE"));
                }
                let preparation = Arc::new(OpencodePreparation {
                    owner: caller.clone(),
                    request: request.clone(),
                    result: Mutex::new(None),
                    #[cfg(all(windows, feature = "remote-observer"))]
                    catalogue_source: Mutex::new(None),
                    settled: Condvar::new(),
                });
                preparations.push(preparation.clone());
                (preparation, true)
            }
        };
        if !owns_creation {
            let mut result = preparation.result.lock();
            while result.is_none() {
                preparation.settled.wait(&mut result);
            }
            self.registry().check_caller(caller)?;
            return result.as_ref().unwrap().clone();
        }
        let current = || {
            if *self.shutting_down.read() {
                return Err(error("RUN_SUPERVISOR_STOPPING"));
            }
            self.registry().check_caller(caller)
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            current()?;
            let profile = self.repository.get_profile(&request.profile_id)?;
            if !request.extra_args.is_empty()
                || matches!(&profile.default_args, Override::Set(args) if !args.is_empty())
            {
                return Err(error("OPENCODE_SESSION_PREPARE_UNSUPPORTED"));
            }
            let legacy =
                profile.read_legacy(&self.repository.metadata_directory().join("config.json"))?;
            let inherited = self.inherited_environment()?;
            let port = super::opencode_prepare::select_port()
                .map_err(|_| error("OPENCODE_SESSION_PREPARE_UNAVAILABLE_BEFORE_CREATE"))?;
            let mut server_request = request.clone();
            server_request.action = LaunchAction::Raw {
                argv: vec![
                    "serve".into(),
                    "--hostname".into(),
                    "127.0.0.1".into(),
                    "--port".into(),
                    port.to_string(),
                ],
            };
            let snapshot = freeze_launch(
                &server_request,
                &profile,
                caller,
                &FreezeContext {
                    inherited: &inherited,
                    terminal: &EnvMap::new(),
                    legacy: legacy.as_ref(),
                    observer: None,
                },
            )?;
            let invocation = build_invocation(&server_request, &snapshot)?;
            let spec = resolve_process(&invocation)?;
            #[cfg(all(windows, feature = "remote-observer"))]
            let witness = (|| {
                let terminal = EnvMap::new();
                let structured = freeze_launch(
                    request,
                    &profile,
                    caller,
                    &FreezeContext {
                        inherited: &inherited,
                        terminal: &terminal,
                        legacy: legacy.as_ref(),
                        observer: None,
                    },
                )
                .ok()?;
                if structured.environment() != snapshot.environment() {
                    return None;
                }
                let (provenance, _) = self.freeze_run_source(caller, &structured, &terminal);
                provenance.selection().ok()?;
                Some(provenance)
            })();
            let (admission, owner) = self.admit_owned_command()?;
            let result = super::opencode_prepare::create_session(
                &spec,
                std::path::Path::new(&request.launch_cwd),
                port,
                admission,
                &current,
            );
            let mut owner = owner;
            owner.settled = true;
            #[cfg(all(windows, feature = "remote-observer"))]
            if result.is_ok() {
                *preparation.catalogue_source.lock() = witness.filter(|v| v.selection().is_ok());
            }
            result
        }))
        .unwrap_or_else(|_| Err(error("OPENCODE_SESSION_OUTCOME_UNKNOWN")));
        *preparation.result.lock() = Some(result.clone());
        preparation.settled.notify_all();
        current()?;
        result
    }
    #[cfg(all(windows, feature = "remote-observer"))]
    fn catalogue_opencode_identity(
        &self,
        caller: &CallerIdentity,
        actual: &LaunchSnapshot,
        provenance: &super::source_provenance::SourceProvenance,
    ) -> Option<OpencodeCatalogueIdentity> {
        use super::native_projection::scoped_fs::Root;
        let request = actual.request();
        if provenance.cli != CliKind::Opencode
            || !matches!(request.action, LaunchAction::ResumeId { .. })
        {
            return None;
        }
        let preparation = self
            .opencode_preparations
            .lock()
            .iter()
            .find(|entry| entry.owner == *caller && entry.request.request_id == request.request_id)?
            .clone();
        let id = preparation.result.lock().as_ref()?.as_ref().ok()?.clone();
        if !prepared_opencode_matches(&preparation.request, request, &id) {
            return None;
        }
        let prepared = preparation.catalogue_source.lock();
        let prepared = prepared.as_ref()?;
        if prepared.cli != provenance.cli
            || prepared.profile_id != provenance.profile_id
            || prepared.profile_revision != provenance.profile_revision
        {
            return None;
        }
        let expected = prepared.selection().ok()?;
        let live = provenance.selection().ok()?;
        let project = expected.project.as_ref()?;
        let launch_project = Root::open(std::path::Path::new(&request.launch_cwd)).ok()?;
        if expected.root.key() != live.root.key() || project.key() != launch_project.key() {
            return None;
        }
        Some(OpencodeCatalogueIdentity {
            native_session_id: id,
            source: expected.root.clone_source().ok()?,
            project: project.clone_source().ok()?,
        })
    }

    pub(crate) fn probe_opencode_database(
        &self,
        caller: &CallerIdentity,
        profile: &super::profiles::Profile,
        cwd: &std::path::Path,
        expected_environment: &EnvMap,
    ) -> Result<String, SafeError> {
        self.resolve_opencode_database(caller, profile, cwd, expected_environment, &EnvMap::new())
            .map(|probe| probe.output)
    }

    fn resolve_opencode_database(
        &self,
        caller: &CallerIdentity,
        profile: &super::profiles::Profile,
        cwd: &std::path::Path,
        expected_environment: &EnvMap,
        terminal: &EnvMap,
    ) -> Result<OpencodeDatabaseProbe, SafeError> {
        let selected =
            super::native_projection::selection::locations(CliKind::Opencode, expected_environment)
                .map_err(error)?;
        let probe = |flavor| -> Result<OpencodeDatabaseProbe, SafeError> {
            let args: &[&str] = match flavor {
                ApiFlavor::V1 => &["db", "path"],
                ApiFlavor::V2 => &["debug", "paths", "db"],
            };
            let output = self.probe_opencode_database_command(
                caller,
                profile,
                cwd,
                expected_environment,
                terminal,
                args,
            )?;
            selected.with_probed_database(&output).map_err(error)?;
            Ok(OpencodeDatabaseProbe { output, flavor })
        };
        let key = (profile.id.clone(), profile.revision.to_string());
        let remembered = self.opencode_probe_argv.lock().get(&key).copied();
        if let Some(flavor) = remembered {
            if let Ok(result) = probe(flavor) {
                return Ok(result);
            }
            self.opencode_probe_argv.lock().remove(&key);
        }
        // 缓存仅优化命令顺序；每次都校验绝对路径、文件名和所选根身份。
        for flavor in [ApiFlavor::V2, ApiFlavor::V1] {
            if let Ok(result) = probe(flavor) {
                self.opencode_probe_argv.lock().insert(key, flavor);
                return Ok(result);
            }
        }
        Err(error("SCOPE_UNKNOWN"))
    }

    /// 在 spawn 前冻结来源与可选 cue；显式库探测失败仅关闭观察，不覆盖已知来源。
    fn freeze_run_source(
        &self,
        caller: &CallerIdentity,
        snapshot: &LaunchSnapshot,
        terminal: &EnvMap,
    ) -> (
        super::source_provenance::SourceProvenance,
        Option<std::path::PathBuf>,
    ) {
        use super::source_provenance::SourceProvenance;
        let needs_source = SourceProvenance::needs_database_probe(snapshot);
        // OPENCODE_PURE 与 with_opencode_observer 的拒绝语义一致：纯净模式下
        // 观察整链禁用，cue 判定也不得触发探测子进程。
        let pure_mode = super::environment::lookup(
            snapshot.environment(),
            std::ffi::OsStr::new("OPENCODE_PURE"),
        )
        .and_then(|value| value.to_str())
        .is_some_and(|value| matches!(value, "true" | "1"));
        let needs_cue = self.observer.is_some()
            && snapshot.observer_requested()
            && !pure_mode
            && snapshot.request().cli == CliKind::Opencode
            && matches!(snapshot.request().action, LaunchAction::ResumeId { .. })
            && SourceProvenance::known_scope(snapshot);
        if !needs_source && !needs_cue {
            return (SourceProvenance::freeze(snapshot), None);
        }
        let probe = (|| {
            let profile = self
                .repository
                .get_profile(&snapshot.request().profile_id)?;
            if profile.revision != snapshot.profile_revision() {
                return Err(error("SCOPE_UNKNOWN"));
            }
            self.resolve_opencode_database(
                caller,
                &profile,
                std::path::Path::new(&snapshot.request().launch_cwd),
                snapshot.environment(),
                terminal,
            )
        })();
        let cue = probe
            .as_ref()
            .ok()
            .filter(|probe| needs_cue && probe.flavor == ApiFlavor::V2)
            .map(|probe| std::path::PathBuf::from(probe.output.trim_end_matches(['\r', '\n'])));
        if needs_cue && probe.is_err() {
            log::warn!("OpenCode refresh cue unavailable: SCOPE_UNKNOWN");
        }
        (
            SourceProvenance::freeze_with_database(snapshot, probe.map(|probe| Some(probe.output))),
            cue,
        )
    }

    fn probe_opencode_database_command(
        &self,
        caller: &CallerIdentity,
        profile: &super::profiles::Profile,
        cwd: &std::path::Path,
        expected_environment: &EnvMap,
        terminal: &EnvMap,
        argv: &[&str],
    ) -> Result<String, SafeError> {
        self.registry().check_caller(caller)?;
        if profile.cli != CliKind::Opencode || self.repository.get_profile(&profile.id)? != *profile
        {
            return Err(error("SCOPE_UNKNOWN"));
        }
        let request = LaunchRequest {
            request_id: format!("db-path-{}", uuid::Uuid::new_v4()),
            tab_id: "metadata".into(),
            run_id: "metadata".into(),
            generation: 1,
            profile_id: profile.id.clone(),
            expected_profile_revision: profile.revision,
            cli: CliKind::Opencode,
            launch_cwd: cwd
                .to_str()
                .ok_or_else(|| error("SCOPE_UNKNOWN"))?
                .to_owned(),
            action: LaunchAction::Raw {
                argv: argv.iter().map(|piece| (*piece).to_owned()).collect(),
            },
            extra_args: vec![],
            cols: 80,
            rows: 24,
        };
        let legacy =
            profile.read_legacy(&self.repository.metadata_directory().join("config.json"))?;
        let inherited = self.inherited_environment()?;
        let snapshot = freeze_launch(
            &request,
            profile,
            caller,
            &FreezeContext {
                inherited: &inherited,
                terminal,
                legacy: legacy.as_ref(),
                observer: None,
            },
        )
        .map_err(|_| error("SCOPE_UNKNOWN"))?;
        if snapshot.environment() != expected_environment {
            return Err(error("SCOPE_UNKNOWN"));
        }
        let invocation =
            build_invocation(&request, &snapshot).map_err(|_| error("SCOPE_UNKNOWN"))?;
        let spec = resolve_process(&invocation).map_err(|_| error("SCOPE_UNKNOWN"))?;
        let (admission, mut owner) = self
            .admit_owned_command()
            .map_err(|_| error("SCOPE_UNKNOWN"))?;
        let current = || {
            if *self.shutting_down.read() {
                return Err(error("SCOPE_UNKNOWN"));
            }
            self.registry()
                .check_caller(caller)
                .map_err(|_| error("SCOPE_UNKNOWN"))
        };
        let result = super::opencode_prepare::probe_database_path(&spec, admission, &current);
        owner.settled = true;
        current()?;
        if self.repository.get_profile(&profile.id)? != *profile {
            return Err(error("SCOPE_UNKNOWN"));
        }
        result
    }
    pub(crate) fn start(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        connect: impl FnOnce(&LaunchStatus) -> Result<OutputRoute<OutputFrame>, SafeError>,
    ) -> Result<LaunchStatus, SafeError> {
        if let Some(status) = self.registry().existing(caller, request)? {
            return Ok(status);
        }
        self.start_admitted(self.admit_start()?, caller, request, connect)
    }

    pub(crate) fn admit_start(&self) -> Result<PreparingStart, SafeError> {
        Ok(self
            .repository
            .admission()
            .begin_start(RuntimeKind::Native)?
            .preparing())
    }

    fn admit_owned_command(&self) -> Result<(PreparingStart, CommandOwner), SafeError> {
        let shutdown = self.shutting_down.read();
        if *shutdown {
            return Err(error("RUN_SUPERVISOR_STOPPING"));
        }
        let admission = self.admit_start()?;
        let owner = self.command_owners.register()?;
        Ok((admission, owner))
    }

    pub(crate) fn start_admitted(
        &self,
        admission: PreparingStart,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        connect: impl FnOnce(&LaunchStatus) -> Result<OutputRoute<OutputFrame>, SafeError>,
    ) -> Result<LaunchStatus, SafeError> {
        self.start_admitted_mode(admission, caller, request, connect, None, None)
    }
    #[cfg(all(windows, feature = "remote-host"))]
    pub(crate) fn start_managed_admitted(
        &self,
        admission: PreparingStart,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        connect: impl FnOnce(&LaunchStatus) -> Result<OutputRoute<OutputFrame>, SafeError>,
        slot: &crate::platform::owned_job_launch::OwnedJobLaunchSlot,
    ) -> Result<LaunchStatus, SafeError> {
        self.start_admitted_mode(admission, caller, request, connect, Some(slot), None)
    }
    #[cfg(all(windows, feature = "remote-observer"))]
    pub(crate) fn start_workbench_managed(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        connect: impl FnOnce(&LaunchStatus) -> Result<OutputRoute<OutputFrame>, SafeError>,
        slot: &crate::platform::owned_job_launch::OwnedJobLaunchSlot,
        check: &dyn Fn() -> Result<(), SafeError>,
    ) -> Result<LaunchStatus, SafeError> {
        if !matches!(request.action, LaunchAction::New) || !request.extra_args.is_empty() {
            return Err(error("REMOTE_LAUNCH_NOT_ALLOWED"));
        }
        check()?;
        self.start_admitted_mode(
            self.admit_start()?,
            caller,
            request,
            connect,
            Some(slot),
            Some(check),
        )
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    pub(crate) fn resume_workbench_managed(
        &self,
        caller: &CallerIdentity,
        original: &LaunchStatus,
        request: &LaunchRequest,
        connect: impl FnOnce(&LaunchStatus) -> Result<OutputRoute<OutputFrame>, SafeError>,
        slot: &crate::platform::owned_job_launch::OwnedJobLaunchSlot,
        check: &dyn Fn() -> Result<(), SafeError>,
    ) -> Result<LaunchStatus, SafeError> {
        if !matches!(request.action, LaunchAction::ResumeId { .. })
            || !request.extra_args.is_empty()
        {
            return Err(error("REMOTE_LAUNCH_NOT_ALLOWED"));
        }
        request.validate()?;
        check()?;
        let prepared = self.admit_start()?;
        let next = RunKey {
            run_id: request.run_id.clone(),
            generation: request.generation,
        };
        self.registry()
            .claim_workbench_resume(caller, original, &next)?;
        let result =
            self.start_admitted_mode(prepared, caller, request, connect, Some(slot), Some(check));
        if result
            .as_ref()
            .is_ok_and(|status| matches!(status.phase, LaunchPhase::Running | LaunchPhase::Exited))
        {
            self.registry()
                .finish_workbench_resume(caller, original, &next, true)?;
        } else {
            let _ = self
                .registry()
                .finish_workbench_resume(caller, original, &next, false);
        }
        result
    }

    fn start_admitted_mode(
        &self,
        mut admission: PreparingStart,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        connect: impl FnOnce(&LaunchStatus) -> Result<OutputRoute<OutputFrame>, SafeError>,
        #[cfg(all(windows, feature = "remote-host"))] managed: Option<
            &crate::platform::owned_job_launch::OwnedJobLaunchSlot,
        >,
        #[cfg(not(all(windows, feature = "remote-host")))] _managed: Option<()>,
        workbench: Option<&dyn Fn() -> Result<(), SafeError>>,
    ) -> Result<LaunchStatus, SafeError> {
        // The long-lived read guard is acquired only immediately before process
        // construction. Channel/document admission happens before it and may
        // synchronously round-trip through the Tauri main event loop.
        let handoff_guard = RefCell::new(None);
        let opencode_cue = RefCell::new(None);
        #[cfg(all(windows, feature = "remote-observer"))]
        let opencode_identity = RefCell::new(None);
        let spawned = Cell::new(false);
        // This route owns the xterm frontend and PTY, independently of the
        // desktop launcher's terminal. Explicit profile env still wins in D08.
        let terminal = EnvMap::from([("TERM".into(), "xterm-256color".into())]);
        #[cfg(all(windows, feature = "remote-host"))]
        let managed_claim = RefCell::new(None);
        let check = || workbench.map_or(Ok(()), |guard| guard());
        let status = self.coordinator.start_routed_with_source(
            caller,
            request,
            || {
                // Checked inside prepare, so an existing receipt still wins before
                // this readiness gate, profile I/O or any route construction.
                check()?;
                if *self.shutting_down.read() {
                    return Err(error("RUN_SUPERVISOR_STOPPING"));
                }
                self.supervisor
                    .as_ref()
                    .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?;
                let profile = self.repository.get_profile(&request.profile_id)?;
                let legacy = profile
                    .read_legacy(&self.repository.metadata_directory().join("config.json"))?;
                let inherited = self.inherited_environment()?;
                let frozen = freeze_launch(
                    request,
                    &profile,
                    caller,
                    &FreezeContext {
                        inherited: &inherited,
                        terminal: &terminal,
                        legacy: legacy.as_ref(),
                        observer: None,
                    },
                )?;
                if workbench.is_some()
                    && (frozen.skip_permissions() == Some(true)
                        || !frozen.default_args().is_empty()
                        || frozen
                            .legacy_default_args()
                            .is_some_and(|args| !args.trim().is_empty())
                        || !matches!(frozen.launcher(), crate::cli::profiles::Launcher::Native))
                {
                    return Err(error("REMOTE_LAUNCH_PROFILE_UNSAFE"));
                }
                check()?;
                Ok(frozen)
            },
            connect,
            |snapshot| {
                // Observer failure never fails preparation or creates another child.
                // Only the reservation winner can mint this per-run capability.
                let codex_identity = (snapshot.request().cli == CliKind::Codex
                    && !matches!(snapshot.request().action, LaunchAction::Raw { .. }))
                .then(|| {
                    let initial = match &snapshot.request().action {
                        LaunchAction::ResumeId { native_session_id } => {
                            uuid::Uuid::parse_str(native_session_id).ok()
                        }
                        _ => None,
                    };
                    crate::version_history::codex_archive_admission::CodexOwnerIdentity::new(
                        initial,
                    )
                });
                let mut observer_failure = None;
                let prepared = self
                    .observer
                    .as_ref()
                    .filter(|_| {
                        snapshot.observer_requested() || snapshot.codex_identity_requested()
                    })
                    .and_then(|host| {
                        let registry = Arc::downgrade(self.registry());
                        let owner = caller.clone();
                        let request_id = request.request_id.clone();
                        let expected = RunKey {
                            run_id: request.run_id.clone(),
                            generation: request.generation,
                        };
                        let authorize = Arc::new(move || {
                            registry.upgrade().is_some_and(|registry| {
                                registry.status(&owner, &request_id).is_ok_and(|status| {
                                    status.run == expected
                                        && matches!(
                                            status.phase,
                                            LaunchPhase::Starting | LaunchPhase::Running
                                        )
                                })
                            })
                        });
                        let authorize_cue = authorize.clone();
                        let prepare = if snapshot.request().cli == CliKind::Opencode {
                            crate::observer_host::ObserverHost::prepare_opencode
                        } else if snapshot.codex_identity_requested() {
                            crate::observer_host::ObserverHost::prepare_codex
                        } else {
                            crate::observer_host::ObserverHost::prepare
                        };
                        match prepare(
                            host,
                            crate::observer_registry::ObserverRun {
                                run_id: request.run_id.clone(),
                                generation: request.generation,
                            },
                            crate::observer_registry::ObserverDelivery::native(
                                &caller.window_label,
                            ),
                            authorize,
                        ) {
                            Ok(prepared) => Some((host, prepared, authorize_cue)),
                            Err(failure) => {
                                observer_failure = Some(match failure.code.as_str() {
                                    "OBSERVER_SERVICE_UNAVAILABLE" => {
                                        "OBSERVER_SERVICE_UNAVAILABLE"
                                    }
                                    "OBSERVER_PLUGIN_UNAVAILABLE" => "OBSERVER_PLUGIN_UNAVAILABLE",
                                    _ => "OBSERVER_PREPARE_FAILED",
                                });
                                log::warn!("Observer unavailable; native launch unchanged");
                                None
                            }
                        }
                    });
                #[cfg(all(windows, feature = "remote-observer"))]
                let mut claude_catalogue = None;
                let (snapshot, observer) = match prepared {
                    Some((host, prepared, authorize_cue)) => {
                        let overlaid = if let Some(plugin) = &prepared.opencode_plugin {
                            snapshot.with_opencode_observer(&prepared.environment, plugin)
                        } else {
                            match &prepared.codex_args {
                                Some(args) => {
                                    snapshot.with_codex_identity(&prepared.environment, args)
                                }
                                None => snapshot
                                    .with_observer(&prepared.environment, &prepared.plugin_dir),
                            }
                        };
                        // 可选覆盖必须能由已选择的 runner 完整表示；失败仅撤销覆盖，
                        // 原始快照仍走同一严格校验，不能放宽 cmd 转义或更换启动器。
                        let overlaid = overlaid.and_then(|next| {
                            #[cfg(all(windows, feature = "remote-observer"))]
                            let next = {
                                let identity = claude_catalogue_seed(&next.request().action);
                                let prepared_identity = identity.and_then(|(id, resume)| {
                                    let candidate = next.with_claude_catalogue_id(id)?;
                                    let proof = Arc::new(if resume {
                                        ClaudeCatalogueIdentity::for_launch(
                                            id,
                                            &next.request().launch_cwd,
                                            true,
                                        )?
                                    } else {
                                        ClaudeCatalogueIdentity::new(
                                            id,
                                            &next.request().launch_cwd,
                                        )?
                                    });
                                    prepared.lease.bind_claude_catalogue(proof.clone()).ok()?;
                                    Some((candidate, proof))
                                });
                                if let Some((candidate, proof)) = prepared_identity {
                                    claude_catalogue = Some(proof);
                                    candidate
                                } else {
                                    next
                                }
                            };
                            let invocation = build_invocation(next.request(), &next)?;
                            resolve_process(&invocation)?;
                            if let Some(args) = &prepared.codex_args {
                                if !super::codex::identity_hooks_supported(&next, args) {
                                    return Err(error("OBSERVER_UNAVAILABLE"));
                                }
                            }
                            if let Some(identity) = &codex_identity {
                                prepared.lease.bind_codex_admission(identity.clone())?;
                            }
                            Ok(next)
                        });
                        match overlaid {
                            Ok(next) => {
                                // 覆盖成功才启动侧通道；失败降级不能留下无有效 lease 的线程。
                                if let LaunchAction::ResumeId { native_session_id } =
                                    &request.action
                                {
                                    if let Some(database) = opencode_cue.borrow_mut().take() {
                                        host.spawn_opencode_db_cue(
                                            prepared.lease.binding().clone(),
                                            authorize_cue,
                                            native_session_id.clone(),
                                            database,
                                            std::time::Duration::from_secs(2),
                                        );
                                    }
                                }
                                (next, Some(prepared.lease))
                            }
                            Err(failure) => {
                                if snapshot.request().cli == CliKind::Codex {
                                    log::warn!(
                                        "Codex identity hook unavailable: stage={}",
                                        identity_failure_stage(&failure)
                                    );
                                }
                                observer_failure = Some("OBSERVER_PREPARE_FAILED");
                                (snapshot.clone(), None)
                            }
                        }
                    }
                    None => (snapshot.clone(), None),
                };
                let shutdown = self.shutting_down.read();
                if *shutdown {
                    return Err(error("RUN_SUPERVISOR_STOPPING"));
                }
                *handoff_guard.borrow_mut() = Some(shutdown);

                let frozen = Arc::new(snapshot);
                let invocation = build_invocation(frozen.request(), &frozen)?;
                let spec = resolve_process(&invocation)?;
                if let Some(identity) = &codex_identity {
                    admission.identify_codex(identity.clone());
                } else if !matches!(frozen.request().action, LaunchAction::Raw { .. }) {
                    admission.identify_cli(frozen.request().cli);
                }
                #[cfg(all(windows, feature = "remote-host"))]
                let claimed = if let Some(slot) = managed {
                    let attempt = if let Some(guard) = workbench {
                        slot.start_native_checked(
                            frozen.clone(),
                            admission.begin_creation(),
                            guard,
                        )?
                    } else {
                        slot.start_native(frozen.clone(), admission.begin_creation())?
                    };
                    Some(slot.claim_for_native_run(Some(attempt))?)
                } else {
                    None
                };
                #[cfg(all(windows, feature = "remote-host"))]
                let (pty, managed_job) = if let Some(claim) = claimed {
                    let pair = (claim.pty.clone(), Some(claim.job.clone()));
                    *managed_claim.borrow_mut() = Some(claim);
                    pair
                } else {
                    (
                        Arc::new(OwnedPty::spawn_admitted(
                            &spec,
                            PtySize {
                                cols: request.cols,
                                rows: request.rows,
                                pixel_width: 0,
                                pixel_height: 0,
                            },
                            admission.begin_creation(),
                        )?),
                        None,
                    )
                };
                #[cfg(not(all(windows, feature = "remote-host")))]
                let pty = Arc::new(OwnedPty::spawn_admitted(
                    &spec,
                    PtySize {
                        cols: request.cols,
                        rows: request.rows,
                        pixel_width: 0,
                        pixel_height: 0,
                    },
                    admission.begin_creation(),
                )?);
                spawned.set(true);
                Ok(FrozenPty {
                    #[cfg(feature = "remote-host")]
                    native_stream: Default::default(),
                    #[cfg(feature = "remote-host")]
                    native_input: Default::default(),
                    pty,
                    #[cfg(all(windows, feature = "remote-host"))]
                    managed_job,
                    snapshot: frozen,
                    #[cfg(all(windows, feature = "remote-observer"))]
                    catalogue_opencode_identity: opencode_identity
                        .borrow_mut()
                        .take()
                        .map(Arc::new),
                    #[cfg(all(windows, feature = "remote-observer"))]
                    catalogue_claude_identity: observer.as_ref().and(claude_catalogue),
                    observer,
                    observer_failure,
                    #[cfg(all(windows, feature = "remote-observer"))]
                    codex_catalogue_identity: codex_identity,
                })
            },
            |snapshot| {
                let (source, cue) = self.freeze_run_source(caller, snapshot, &terminal);
                #[cfg(all(windows, feature = "remote-observer"))]
                {
                    *opencode_identity.borrow_mut() =
                        self.catalogue_opencode_identity(caller, snapshot, &source);
                }
                *opencode_cue.borrow_mut() = cue;
                source
            },
        )?;
        if spawned.get() {
            // Publication precedes external handoff. Even a panic, lost command
            // response or document revocation cannot discard the owned child.
            let resource = self.registry().retained_resource(&status.run)?;
            let supervisor = self
                .supervisor
                .as_ref()
                .expect("prepare required supervisor");
            let registry = self.registry().clone();
            let adopted = catch_unwind(AssertUnwindSafe(|| {
                supervisor.adopt(registry, &status.run, resource.clone())
            }));
            #[cfg(all(windows, feature = "remote-host"))]
            if let (Some(slot), Some(claim)) = (managed, managed_claim.borrow().as_ref()) {
                // Only the original supervisor's actual insertion can release
                // unpublished custody, including adoption failures after insertion.
                slot.complete_native_transfer(&claim.job, &resource)?;
            }
            if !matches!(adopted, Ok(Ok(()))) {
                return Err(error("RUN_HANDOFF_FAILED"));
            }
            #[cfg(all(windows, feature = "remote-observer"))]
            if let Some(identity) = &resource.process.codex_catalogue_identity {
                self.registry()
                    .record_catalogue_adoption(&status.run, &resource, identity.clone());
            }
            #[cfg(all(windows, feature = "remote-observer"))]
            if let Some(identity) = &resource.process.catalogue_claude_identity {
                self.registry().record_claude_catalogue_adoption(
                    &status.run,
                    &resource,
                    identity.clone(),
                );
            }
            #[cfg(all(windows, feature = "remote-observer"))]
            if let Some(identity) = &resource.process.catalogue_opencode_identity {
                self.registry().record_opencode_catalogue_adoption(
                    &status.run,
                    &resource,
                    identity.clone(),
                );
            }
        }
        handoff_guard.borrow_mut().take();
        Ok(status)
    }

    pub(crate) fn begin_shutdown(&self) {
        *self.shutting_down.write() = true;
    }

    /// Only meaningful after admission closure. This observes original command
    /// owners settling; it does not join their operating-system threads.
    #[cfg(feature = "remote-host")]
    pub(crate) fn commands_settled_after_shutdown(&self) -> bool {
        self.command_shutdown_observation() == CommandShutdownObservation::Joined
    }
    #[cfg(feature = "remote-host")]
    pub(crate) fn command_shutdown_observation(&self) -> CommandShutdownObservation {
        let shutdown = self.shutting_down.read();
        if !*shutdown {
            return CommandShutdownObservation::Pending;
        }
        let active = *self.command_owners.active.lock();
        let mut threads = self.command_owners.threads.lock();
        self.command_owners.join_finished(&mut threads);
        if active != 0 || !threads.is_empty() {
            CommandShutdownObservation::Pending
        } else if self
            .command_owners
            .thread_failed
            .load(std::sync::atomic::Ordering::Acquire)
        {
            CommandShutdownObservation::Unknown
        } else {
            CommandShutdownObservation::Joined
        }
    }

    /// 普通 run 与一次性 command 分别保有 child；退出必须等待两类 owner 收口。
    pub(crate) fn wait_for_commands(&self) {
        const SHUTDOWN_REAP_TIMEOUT: Duration = Duration::from_secs(5);
        let started = Instant::now();
        let mut active = self.command_owners.active.lock();
        while *active != 0 {
            let remaining = SHUTDOWN_REAP_TIMEOUT.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                log::warn!("native command shutdown timed out with unresolved owners");
                return;
            }
            self.command_owners.settled.wait_for(&mut active, remaining);
        }
    }

    /// 一次性 CLI 子命令：复用启动完全相同的 profile/环境冻结与 argv 构造，但
    /// 不注册 run、不建立 document/输出路由、不返回 tab。用于 `codex unarchive`
    /// 这类必须由 CLI 自己执行的会话状态变更——Desk 不得搬动 CLI 的归档文件。
    /// 子进程仍走 PTY 与既有 admission 门禁，因此窗口/维护冻结语义保持一致；
    /// 输出丢弃，仅以退出状态判定成功。
    #[cfg(test)]
    pub(crate) fn run_command(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
    ) -> Result<(), SafeError> {
        self.run_command_observed(caller, request, None)
    }

    pub(crate) fn run_command_observed(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        trace: Option<super::activity_diagnostics::Trace>,
    ) -> Result<(), SafeError> {
        self.run_command_guarded(caller, request, trace, None)
    }

    pub(crate) fn run_command_guarded(
        &self,
        caller: &CallerIdentity,
        request: &LaunchRequest,
        trace: Option<super::activity_diagnostics::Trace>,
        guard: Option<(String, super::native_rename::RenameFence)>,
    ) -> Result<(), SafeError> {
        if let Some((_, check)) = &guard {
            check()?;
        }
        self.registry().check_caller(caller)?;
        if *self.shutting_down.read() {
            return Err(error("RUN_SUPERVISOR_STOPPING"));
        }
        let profile = self.repository.get_profile(&request.profile_id)?;
        let legacy =
            profile.read_legacy(&self.repository.metadata_directory().join("config.json"))?;
        let inherited = self.inherited_environment()?;
        let snapshot = freeze_launch(
            request,
            &profile,
            caller,
            &FreezeContext {
                inherited: &inherited,
                terminal: &EnvMap::new(),
                legacy: legacy.as_ref(),
                // 一次性命令不安装 observer：它没有 run 身份可供授权回调核验。
                observer: None,
            },
        )?;
        if let Some((root, check)) = &guard {
            if request.cli != CliKind::Codex
                || !matches!(&request.action, LaunchAction::Unarchive { .. })
                || !snapshot.default_args().is_empty()
                || snapshot
                    .legacy_default_args()
                    .is_some_and(|args| !args.is_empty())
                || !snapshot.extra_args().is_empty()
            {
                return Err(error("ARCHIVE_ARGUMENTS_UNSUPPORTED"));
            }
            let selected =
                super::native_projection::selection::locations(request.cli, snapshot.environment())
                    .map_err(error)?;
            let held = selected.open_root(CliKind::Codex).map_err(error)?;
            if held.key() != root {
                return Err(error("SCOPE_STALE"));
            }
            held.source_current().map_err(error)?;
            check()?;
        }
        let invocation = build_invocation(request, &snapshot)?;
        let spec = resolve_process(&invocation)?;
        let mut admission = self.admit_start()?;
        let registry = self.registry().clone();
        let caller = caller.clone();
        let shutting_down = self.shutting_down.clone();
        let command_owners = self.command_owners.clone();
        let size = PtySize {
            cols: request.cols,
            rows: request.rows,
            pixel_width: 0,
            pixel_height: 0,
        };
        let (sender, receiver) = std::sync::mpsc::sync_channel::<Result<(), SafeError>>(1);
        // worker 先建立、child 后创建；线程创建失败时从未产生无 owner 的 child。
        let command_admission = self.shutting_down.read();
        self.command_owners
            .spawn_admitted(&command_admission, "native-command-owner", move || {
                let mut response = Some(sender);
                let provider_started = std::cell::Cell::new(false);
                let mut reply = |result: Result<(), SafeError>| {
                    if let Some(sender) = response.take() {
                        if let Some(trace) = trace.as_ref().filter(|_| provider_started.get()) {
                            trace.record(
                                super::activity_diagnostics::Stage::Provider,
                                if result.is_ok() {
                                    super::activity_diagnostics::Status::Ok
                                } else {
                                    super::activity_diagnostics::Status::Failed
                                },
                            );
                        }
                        let _ = sender.send(result);
                    }
                };
                let shutdown = shutting_down.read();
                if *shutdown {
                    reply(Err(error("RUN_SUPERVISOR_STOPPING")));
                    return;
                }
                // 与 Ticket::begin 相同的提交点：撤销先到则不创建 child；提交后
                // document/回执消失也不撤销后台保有的精确 child。
                if let Err(failure) = registry.check_caller(&caller) {
                    reply(Err(failure));
                    return;
                }
                // read guard 仍在：begin_shutdown 不可能先越过门禁再漏掉此 owner。
                let mut command_owner = match command_owners.register() {
                    Ok(owner) => owner,
                    Err(failure) => {
                        reply(Err(failure));
                        return;
                    }
                };
                if let Some((_, check)) = &guard {
                    if let Err(failure) = check() {
                        command_owner.settled = true;
                        reply(Err(failure));
                        return;
                    }
                }
                let pty = match OwnedPty::spawn_admitted(&spec, size, admission.begin_creation()) {
                    Ok(pty) => pty,
                    Err(failure) => {
                        command_owner.settled = true;
                        reply(Err(failure));
                        return;
                    }
                };
                // shutdown 的读门禁直到此 worker 已保有 child 才释放。
                if let Some(trace) = &trace {
                    provider_started.set(true);
                    trace.record(
                        super::activity_diagnostics::Stage::Provider,
                        super::activity_diagnostics::Status::Started,
                    );
                }
                let reader_failed = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let reader_state = reader_failed.clone();
                let drain_owners = command_owners.clone();
                let mut stopping = match pty.take_reader() {
                    Ok(mut reader) => {
                        match command_owners.spawn_admitted(
                            &shutdown,
                            "native-command-drain",
                            move || {
                                let mut discard = [0u8; 4096];
                                loop {
                                    match reader.read(&mut discard) {
                                        Ok(0) => break,
                                        Ok(_) => {}
                                        Err(_) => {
                                            drain_owners
                                                .thread_failed
                                                .store(true, std::sync::atomic::Ordering::Release);
                                            reader_state
                                                .store(true, std::sync::atomic::Ordering::Release);
                                            break;
                                        }
                                    }
                                }
                            },
                        ) {
                            Ok(_) => false,
                            Err(_) => {
                                command_owners
                                    .thread_failed
                                    .store(true, std::sync::atomic::Ordering::Release);
                                reply(Err(error("COMMAND_FAILED")));
                                true
                            }
                        }
                    }
                    Err(failure) => {
                        command_owners
                            .thread_failed
                            .store(true, std::sync::atomic::Ordering::Release);
                        reply(Err(failure));
                        true
                    }
                };
                drop(shutdown); // The original drain handle has now been published too.
                let deadline = Instant::now() + Duration::from_secs(30);
                loop {
                    match pty.try_wait() {
                        Ok(Some(status)) => {
                            command_owner.settled = true;
                            reply(if status.success() {
                                Ok(())
                            } else {
                                Err(error("COMMAND_FAILED"))
                            });
                            return;
                        }
                        Ok(None) => {}
                        Err(failure) => {
                            reply(Err(failure));
                            stopping = true;
                        }
                    }
                    if !stopping {
                        let failure = if *shutting_down.read() {
                            Some(error("RUN_SUPERVISOR_STOPPING"))
                        } else if reader_failed.load(std::sync::atomic::Ordering::Acquire) {
                            Some(error("COMMAND_FAILED"))
                        } else if Instant::now() >= deadline {
                            Some(error("COMMAND_TIMEOUT"))
                        } else {
                            None
                        };
                        if let Some(failure) = failure {
                            reply(Err(failure));
                            stopping = true;
                        }
                    }
                    if stopping {
                        // 错误回执不是退出证明。终止/等待失败仍保留原始 handle 与
                        // admission ticket，定间隔重试到真实 reap，不再 blocking wait。
                        let _ = pty.terminate_root();
                    }
                    std::thread::sleep(Duration::from_millis(if stopping { 100 } else { 25 }));
                }
            })
            .map_err(|_| error("PROCESS_START_FAILED"))?;
        drop(command_admission);
        receiver.recv().map_err(|_| error("LAUNCH_STATE_UNKNOWN"))?
    }

    pub(crate) fn access(
        self: &Arc<Self>,
        caller: &CallerIdentity,
        run: &RunKey,
    ) -> Result<RunAccess, SafeError> {
        let resource = self.registry().resource(caller, run)?;
        Ok(RunAccess {
            registry: self.registry().clone(),
            caller: caller.clone(),
            run: run.clone(),
            resource,
        })
    }
}

#[derive(Clone)]
pub(crate) struct RunAccess {
    registry: Arc<RunRegistry<NativeRun>>,
    caller: CallerIdentity,
    run: RunKey,
    resource: Arc<NativeRun>,
}
impl std::fmt::Debug for RunAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RunAccess(<redacted>)")
    }
}
impl RunAccess {
    #[cfg(feature = "remote-host")]
    pub(crate) fn check_remote_admission(
        &self,
        original: &Arc<NativeRun>,
    ) -> Result<(), SafeError> {
        self.check_mutation()?;
        if !Arc::ptr_eq(&self.resource, original) {
            return Err(error("FORBIDDEN"));
        }
        Ok(())
    }
    fn check_mutation(&self) -> Result<(), SafeError> {
        let current = self.registry.mutation_resource(&self.caller, &self.run)?;
        if !Arc::ptr_eq(&current, &self.resource) {
            return Err(error("FORBIDDEN"));
        }
        Ok(())
    }
    fn check(&self) -> Result<(), SafeError> {
        let current = self.registry.resource(&self.caller, &self.run)?;
        if !Arc::ptr_eq(&current, &self.resource) {
            return Err(error("FORBIDDEN"));
        }
        Ok(())
    }
    pub(crate) fn with_writer<T>(
        &self,
        operation: impl FnOnce(&mut (dyn Write + Send)) -> io::Result<T>,
    ) -> Result<T, SafeError> {
        #[cfg(feature = "remote-host")]
        if self.resource.process.native_input.get().is_some() {
            return Err(error("NATIVE_WRITER_ADOPTED"));
        }
        self.with_original_writer(operation)
    }
    fn with_original_writer<T>(
        &self,
        operation: impl FnOnce(&mut (dyn Write + Send)) -> io::Result<T>,
    ) -> Result<T, SafeError> {
        self.check_mutation()?;
        self.resource
            .process
            .pty
            .with_writer(|writer| {
                // Revalidate after the shared write/resize mutation region.
                Ok(self
                    .check_mutation()
                    .and_then(|()| operation(writer).map_err(|_| error("PTY_WRITE_FAILED"))))
            })
            .map_err(|_| error("PTY_WRITE_FAILED"))?
    }
    pub(crate) fn write_frame(
        &self,
        bytes: &[u8],
    ) -> Result<crate::terminal_input::HostWriteResult, SafeError> {
        self.check_mutation()?;
        #[cfg(feature = "remote-host")]
        if let Some(input) = self.resource.process.native_input.get() {
            let current = self.clone();
            let result = input
                .commit(bytes, move || current.check_mutation().is_ok())
                .map_err(|_| error("PTY_WRITE_FAILED"))?;
            return Ok(crate::terminal_input::HostWriteResult {
                state: if result.complete {
                    crate::terminal_input::InputWriteState::HostWritten
                } else {
                    crate::terminal_input::InputWriteState::PartialOrUnknown
                },
                confirmed_bytes: result.confirmed_bytes,
            });
        }
        self.with_original_writer(|writer| {
            Ok(crate::terminal_input::write_host_frame(writer, bytes))
        })
    }
    pub(crate) fn protocol_frame(
        &self,
        bytes: &[u8],
        source: Option<&crate::terminal_input::ProtocolSource>,
    ) -> Result<crate::terminal_input::ProtocolWriteReceipt, SafeError> {
        self.check_mutation()?;
        #[cfg(feature = "remote-host")]
        if let Some(input) = self.resource.process.native_input.get() {
            if let Some(source) = source {
                self.check_protocol_source(source)?;
            }
            let current = self.clone();
            let context = source.cloned();
            let result = input
                .protocol_from_source(bytes, source.map(|s| s.through_offset.get()), move || {
                    current.check_mutation().is_ok()
                        && context
                            .as_ref()
                            .is_none_or(|source| current.check_protocol_source(source).is_ok())
                })
                .map_err(|_| error("NATIVE_PROTOCOL_SOURCE_REJECTED"))?;
            return Ok(match result {
                cc_desk_remote_host::native_host::NativeProtocolResult::NativeOwned => {
                    crate::terminal_input::ProtocolWriteReceipt::native_owned(
                        &self.run,
                        source.cloned(),
                    )
                }
                cc_desk_remote_host::native_host::NativeProtocolResult::Written(result) => {
                    crate::terminal_input::ProtocolWriteReceipt::from_host(
                        crate::terminal_input::HostWriteResult {
                            state: if result.complete {
                                crate::terminal_input::InputWriteState::HostWritten
                            } else {
                                crate::terminal_input::InputWriteState::PartialOrUnknown
                            },
                            confirmed_bytes: result.confirmed_bytes,
                        },
                    )
                }
            });
        }
        #[cfg(not(feature = "remote-host"))]
        let _ = source;
        self.with_original_writer(|writer| {
            Ok(crate::terminal_input::ProtocolWriteReceipt::from_host(
                crate::terminal_input::write_host_frame(writer, bytes),
            ))
        })
    }
    #[cfg(feature = "remote-host")]
    fn check_protocol_source(
        &self,
        source: &crate::terminal_input::ProtocolSource,
    ) -> Result<(), SafeError> {
        self.check_mutation()?;
        let stream = self
            .resource
            .process
            .native_stream
            .get()
            .and_then(std::sync::Weak::upgrade)
            .ok_or_else(|| error("NATIVE_PROTOCOL_SOURCE_REJECTED"))?;
        if source.stream_epoch != stream.stream_epoch()
            || source.through_offset.get() == 0
            || source.through_offset.get() > stream.sent_offset().get()
        {
            return Err(error("NATIVE_PROTOCOL_SOURCE_REJECTED"));
        }
        Ok(())
    }
    pub(crate) fn resize(&self, size: PtySize) -> Result<(), SafeError> {
        self.check_mutation()?;
        #[cfg(feature = "remote-host")]
        if let Some(input) = self.resource.process.native_input.get() {
            let current = self.clone();
            return input
                .resize(size.rows, size.cols, move || {
                    current.check_mutation().is_ok()
                })
                .map_err(|_| error("HOST_RESIZE_FAILED"));
        }
        self.resource
            .process
            .pty
            .resize_checked(size, || self.check_mutation())
    }
    pub(crate) fn resize_receipt(&self) -> crate::terminal_input::NativeResizeReceipt {
        let status = "unavailable";
        #[cfg(feature = "remote-host")]
        let status = self
            .resource
            .process
            .native_input
            .get()
            .map_or(status, |input| match input.canonical_status() {
                cc_desk_remote_host::native_host::NativeCanonicalStatus::Complete => "complete",
                cc_desk_remote_host::native_host::NativeCanonicalStatus::LocalOnly => "local-only",
                cc_desk_remote_host::native_host::NativeCanonicalStatus::Unavailable => {
                    "unavailable"
                }
            });
        crate::terminal_input::NativeResizeReceipt {
            state: "resized",
            canonical_output: status,
        }
    }
    pub(crate) fn terminate_root(&self) -> Result<(), SafeError> {
        self.check()?;
        self.resource.process.pty.terminate_root()
    }
    pub(crate) fn snapshot(&self) -> Result<Arc<LaunchSnapshot>, SafeError> {
        self.check()?;
        Ok(self.resource.process.snapshot.clone())
    }
}

// Fixed diagnostic vocabulary; never return a parser/manifest field verbatim.
fn identity_failure_stage(failure: &SafeError) -> &'static str {
    match (failure.code.as_str(), failure.field.as_deref()) {
        ("OBSERVER_PREPARE_FAILED", Some("codexTransportRoute")) => "transport-route",
        ("OBSERVER_PREPARE_FAILED", Some("codexHookConfiguration")) => "hook-configuration",
        _ => "identity-prepare",
    }
}
#[cfg(feature = "remote-host")]
impl NativeRun {
    pub(crate) fn remote_input(
        &self,
    ) -> Option<cc_desk_remote_host::native_host::NativeLocalInput> {
        self.process.native_input.get().cloned()
    }
}
#[cfg(feature = "remote-host")]
pub(crate) enum NativeProducerSlot {
    Available(Box<cc_desk_remote_host::native_host::NativeRunProducer>),
    CheckedOut,
    Consumed,
}
#[cfg(feature = "remote-host")]
pub(crate) struct NativeCanonicalRun {
    pub(crate) producer: NativeProducerSlot,
    input: cc_desk_remote_host::native_host::NativeLocalInput,
    _directory: tempfile::TempDir,
    pub(crate) scope: cc_desk_remote_host::native_host::NativeSessionScope,
}
#[cfg(feature = "remote-host")]
impl NativeCanonicalRun {
    pub(crate) fn remote_scope(
        &self,
    ) -> Result<cc_desk_remote_host::native_host::NativeSessionScope, SafeError> {
        if self.input.canonical_status()
            != cc_desk_remote_host::native_host::NativeCanonicalStatus::Complete
        {
            return Err(error("NATIVE_CANONICAL_UNAVAILABLE"));
        }
        Ok(self.scope.clone())
    }
    pub(crate) fn observe_writer(
        &mut self,
        budget: Duration,
    ) -> cc_desk_remote_host::native_host::NativeWriterRetirement {
        match &mut self.producer {
            NativeProducerSlot::Available(producer) => {
                let _ = producer.join(budget);
            }
            NativeProducerSlot::CheckedOut => {
                return cc_desk_remote_host::native_host::NativeWriterRetirement::Pending
            }
            NativeProducerSlot::Consumed => {}
        }
        self.input.retirement()
    }
}
#[cfg(feature = "remote-host")]
struct OriginalNativeWriter {
    resource: Arc<NativeRun>,
    authority: crate::run_supervisor::NativeRunAuthority,
}
#[cfg(feature = "remote-host")]
impl cc_desk_remote_host::native_host::NativeOriginalIo for OriginalNativeWriter {
    fn frame(
        &mut self,
        bytes: &[u8],
        authorize: Box<dyn FnOnce() -> bool + Send>,
    ) -> Result<
        cc_desk_remote_host::native_host::NativeFrameResult,
        cc_desk_remote_host::native_host::NativeIoError,
    > {
        use cc_desk_remote_host::native_host::{NativeFrameResult, NativeIoError as Reject};
        // Hold the ORIGINAL mutation region for the complete frame+flush. Both
        // resource lifetime and the operation's own authority are checked here.
        self.resource
            .process
            .pty
            .with_writer(|writer| {
                if self.authority.check(&self.resource).is_err() || !authorize() {
                    return Ok(Err(Reject::Policy));
                }
                let mut offset = 0;
                let mut interrupted = 16;
                while offset < bytes.len() {
                    match writer.write(&bytes[offset..]) {
                        Ok(n) if n > 0 && n <= bytes.len() - offset => offset += n,
                        Err(e) if e.kind() == io::ErrorKind::Interrupted && interrupted > 0 => {
                            interrupted -= 1
                        }
                        _ => break,
                    }
                }
                Ok(Ok(NativeFrameResult {
                    complete: offset == bytes.len() && writer.flush().is_ok(),
                    confirmed_bytes: offset as u64,
                }))
            })
            .map_err(|_| Reject::Continuity)?
    }
    fn resize(
        &mut self,
        rows: u16,
        columns: u16,
        authorize: Box<dyn FnOnce() -> bool + Send>,
    ) -> Result<(u16, u16), cc_desk_remote_host::native_host::NativeIoError> {
        use cc_desk_remote_host::native_host::NativeIoError as Reject;
        self.resource
            .process
            .pty
            .resize_checked_reported(
                PtySize {
                    rows,
                    cols: columns,
                    pixel_width: 0,
                    pixel_height: 0,
                },
                || {
                    self.authority.check(&self.resource)?;
                    if !authorize() {
                        return Err(error("FORBIDDEN"));
                    }
                    Ok(())
                },
            )
            .map(|actual| (actual.rows, actual.cols))
            .map_err(|e| match e.code.as_str() {
                "FORBIDDEN" | "RUN_NOT_READY" => Reject::Policy,
                _ => Reject::Continuity,
            })
    }
}
#[cfg(feature = "remote-host")]
pub(crate) fn prepare_native_canonical(
    run: &RunKey,
    resource: Arc<NativeRun>,
    authority: crate::run_supervisor::NativeRunAuthority,
) -> Result<
    (
        NativeCanonicalRun,
        cc_desk_remote_host::native_host::NativeOutputIngress,
    ),
    SafeError,
> {
    authority.check(&resource)?;
    let directory = tempfile::Builder::new()
        .prefix("cc-native-canonical-")
        .tempdir()
        .map_err(|_| error("NATIVE_CANONICAL_STORAGE"))?;
    let journal = cc_desk_remote_host::journal::Journal::open(&directory.path().join("run.sqlite"))
        .map_err(|_| error("NATIVE_CANONICAL_STORAGE"))?;
    let request = resource.process.snapshot.request();
    let mut producer = cc_desk_remote_host::native_host::NativeRunProducer::start_resource(
        journal,
        OriginalNativeWriter {
            resource: resource.clone(),
            authority,
        },
        run.run_id.clone(),
        run.generation,
        usize::from(request.rows),
        usize::from(request.cols),
    )
    .map_err(|_| error("NATIVE_CANONICAL_UNAVAILABLE"))?;
    let output = producer
        .take_output()
        .map_err(|_| error("NATIVE_CANONICAL_UNAVAILABLE"))?;
    let input = producer.local_input();
    resource
        .process
        .native_input
        .set(input.clone())
        .map_err(|_| error("NATIVE_CANONICAL_ALREADY_OWNED"))?;
    Ok((
        NativeCanonicalRun {
            scope: producer.native_scope(),
            producer: NativeProducerSlot::Available(Box::new(producer)),
            input,
            _directory: directory,
        },
        output,
    ))
}

#[cfg(test)]
#[path = "../tests/native_cli_opencode_preparations.rs"]
mod opencode_preparation_tests;

#[cfg(test)]
#[path = "../tests/native_cli_opencode_probe.rs"]
mod opencode_probe_tests;

#[cfg(test)]
mod owned_command_tests {
    use super::*;

    #[cfg(all(windows, feature = "remote-observer"))]
    #[test]
    fn claude_catalogue_requires_authenticated_startup_for_fresh_id_and_project() {
        let project = tempfile::tempdir().unwrap();
        let cwd = project.path().to_str().unwrap();
        let id = uuid::Uuid::new_v4();
        let startup = serde_json::json!({
            "hook_event_name": "SessionStart", "source": "startup",
            "cwd": cwd, "session_id": id.to_string(),
        });
        for (key, val) in [
            ("source", serde_json::json!("resume")),
            ("hook_event_name", serde_json::json!("Notification")),
            ("cwd", serde_json::json!("different-directory")),
            (
                "session_id",
                serde_json::json!(uuid::Uuid::new_v4().to_string()),
            ),
        ] {
            let proof = ClaudeCatalogueIdentity::new(id, cwd).unwrap();
            assert!(proof.current().is_none());
            let mut wrong = startup.clone();
            wrong[key] = val;
            proof.observe(&wrong);
            assert!(proof.current().is_none());
        }
        let proof = ClaudeCatalogueIdentity::new(id, cwd).unwrap();
        proof.observe(&startup);
        assert_eq!(proof.current().map(|(id, _)| id), Some(id));
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    #[test]
    fn workbench_resume_claude_requires_resume_proof_for_exact_native_id_and_cwd() {
        let project = tempfile::tempdir().unwrap();
        let cwd = project.path().to_str().unwrap();
        let id = uuid::Uuid::new_v4();
        let proof = ClaudeCatalogueIdentity::for_launch(id, cwd, true).unwrap();
        let mut hook = serde_json::json!({
            "hook_event_name": "SessionStart", "source": "startup",
            "cwd": cwd, "session_id": id.to_string(),
        });
        proof.observe(&hook);
        assert!(proof.current().is_none());
        hook["source"] = "resume".into();
        proof.observe(&hook);
        assert_eq!(proof.current().map(|(id, _)| id), Some(id));
        hook["session_id"] = uuid::Uuid::new_v4().to_string().into();
        proof.observe(&hook);
        assert!(proof.current().is_none());
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    #[test]
    fn local_claude_resume_id_requires_the_existing_resume_proof() {
        let project = tempfile::tempdir().unwrap();
        let cwd = project.path().to_str().unwrap();
        let expected = uuid::Uuid::new_v4();
        let action = LaunchAction::ResumeId {
            native_session_id: expected.to_string(),
        };
        let (id, resume) = claude_catalogue_seed(&action).unwrap();
        assert_eq!((id, resume), (expected, true));
        assert!(claude_catalogue_seed(&LaunchAction::ResumePicker {
            scope: super::super::types::ResumeScope::CurrentProject,
        })
        .is_none());
        assert!(claude_catalogue_seed(&LaunchAction::Raw { argv: vec![] }).is_none());

        use crate::observer_registry::{ObserverDelivery, ObserverRegistry, ObserverRun};
        let proof = Arc::new(ClaudeCatalogueIdentity::for_launch(id, cwd, resume).unwrap());
        let observers = Arc::new(ObserverRegistry::new());
        let lease = observers
            .lease(
                ObserverRun {
                    run_id: format!("run-{}", uuid::Uuid::new_v4().simple()),
                    generation: 1,
                },
                ObserverDelivery::native("main"),
                Arc::new(|| true),
            )
            .unwrap();
        lease.bind_claude_catalogue(proof.clone()).unwrap();
        let mut event = serde_json::json!({
            "hook_event_name": "SessionStart", "source": "startup",
            "cwd": cwd, "session_id": id.to_string(),
        });
        let bytes = |value: &serde_json::Value| serde_json::to_vec(value).unwrap();
        observers
            .accept_event(lease.binding(), "startup", &bytes(&event))
            .unwrap();
        assert!(proof.current().is_none());
        event["source"] = "resume".into();
        let mut stale = lease.binding().clone();
        stale.run.generation += 1;
        assert!(observers
            .accept_event(&stale, "resume", &bytes(&event))
            .is_err());
        assert!(proof.current().is_none());
        observers
            .accept_event(lease.binding(), "resume", &bytes(&event))
            .unwrap();
        assert_eq!(proof.current().map(|(id, _)| id), Some(expected));
        event["cwd"] = "another-project".into();
        observers
            .accept_event(lease.binding(), "conflict", &bytes(&event))
            .unwrap();
        assert!(proof.current().is_none());
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    #[test]
    fn claude_catalogue_conflict_retires_original_binding_without_rebinding() {
        let project = tempfile::tempdir().unwrap();
        let cwd = project.path().to_str().unwrap();
        let id = uuid::Uuid::new_v4();
        let startup = serde_json::json!({
            "hook_event_name": "SessionStart", "source": "startup",
            "cwd": cwd, "session_id": id.to_string(),
        });
        for (field, value) in [
            (
                "session_id",
                serde_json::json!(uuid::Uuid::new_v4().to_string()),
            ),
            ("cwd", serde_json::json!("different-directory")),
        ] {
            let proof = ClaudeCatalogueIdentity::new(id, cwd).unwrap();
            proof.observe(&startup);
            assert!(proof.current().is_some());
            proof.observe(&serde_json::json!({"hook_event_name": "Notification"}));
            assert!(proof.current().is_some());

            let mut switched = startup.clone();
            switched["source"] = serde_json::json!("resume");
            switched[field] = value;
            proof.observe(&switched);
            assert!(proof.current().is_none());
            proof.observe(&startup);
            assert!(proof.current().is_none());

            // 冲突先抵达时，迟到的启动事件也不能激活旧绑定。
            let pending = ClaudeCatalogueIdentity::new(id, cwd).unwrap();
            pending.observe(&switched);
            pending.observe(&startup);
            assert!(pending.current().is_none());
        }
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    #[test]
    fn opencode_catalogue_prepared_identity_resolves_only_the_original_launch() {
        let created = LaunchRequest {
            request_id: "request-a".into(),
            tab_id: "tab-a".into(),
            run_id: "run-a".into(),
            generation: 1,
            profile_id: "profile-a".into(),
            expected_profile_revision: crate::cli::types::WireU64::parse("1").unwrap(),
            cli: CliKind::Opencode,
            launch_cwd: "fixture-project".into(),
            action: LaunchAction::New,
            extra_args: vec![],
            cols: 80,
            rows: 24,
        };
        let mut resume = created.clone();
        resume.action = LaunchAction::ResumeId {
            native_session_id: "ses_owned".into(),
        };
        resume.cols = 121;
        assert!(prepared_opencode_matches(&created, &resume, "ses_owned"));
        assert!(!prepared_opencode_matches(&created, &resume, "ses_other"));
        assert!(!prepared_opencode_matches(&created, &created, "ses_owned"));
        let mut changed = resume.clone();
        changed.generation += 1;
        assert!(!prepared_opencode_matches(&created, &changed, "ses_owned"));
        changed = resume.clone();
        changed.launch_cwd = "unrelated-project".into();
        assert!(!prepared_opencode_matches(&created, &changed, "ses_owned"));
        changed = resume.clone();
        changed.profile_id = "different-profile".into();
        assert!(!prepared_opencode_matches(&created, &changed, "ses_owned"));
        changed = resume;
        changed.extra_args.push("--fixture".into());
        assert!(!prepared_opencode_matches(&created, &changed, "ses_owned"));
    }
    #[cfg(feature = "remote-host")]
    #[test]
    #[allow(non_snake_case)]
    fn CommandThreads_KnownNotCreatedFailureCreatesNoOwnerAndDoesNotPoisonExit_100() {
        let temp = tempfile::tempdir().unwrap();
        let repository =
            WorkspaceRepository::open(temp.path().join("metadata/workspace.json")).unwrap();
        let service = LaunchService::new(repository, Some(EnvMap::new()), None);
        service
            .command_owners
            .fail_next_thread_spawn
            .store(true, std::sync::atomic::Ordering::Release);
        let result = service.command_owners.spawn_admitted(
            &service.shutting_down.read(),
            "TEST_ONLY_NOT_CREATED",
            || panic!("known non-created task ran"),
        );
        service.begin_shutdown();
        assert_eq!(result.unwrap_err().code, "COMMAND_THREAD_NOT_CREATED");
        assert_eq!(*service.command_owners.active.lock(), 0);
        assert!(service.command_owners.threads.lock().is_empty());
        assert_eq!(
            service.command_shutdown_observation(),
            CommandShutdownObservation::Joined
        );
    }
    #[cfg(feature = "remote-host")]
    #[test]
    #[allow(non_snake_case)]
    fn CommandThreads_ShutdownCannotCrossSpawnPublicationAndClosedGateRejectsLateTask_099() {
        let temp = tempfile::tempdir().unwrap();
        let repository =
            WorkspaceRepository::open(temp.path().join("metadata/workspace.json")).unwrap();
        let service = Arc::new(LaunchService::new(repository, Some(EnvMap::new()), None));
        let gate = service.shutting_down.read();
        let (release, wait) = std::sync::mpsc::channel();
        service
            .command_owners
            .spawn_admitted(&gate, "TEST_ONLY_COMMAND_STOCK", move || {
                let _ = wait.recv_timeout(Duration::from_secs(3));
            })
            .unwrap();
        let original = service.clone();
        let (closed, done) = std::sync::mpsc::channel();
        let shutdown = std::thread::spawn(move || {
            original.begin_shutdown();
            let _ = closed.send(());
        });
        let blocked = done.try_recv().is_err();
        drop(gate);
        let did_close = done.recv_timeout(Duration::from_secs(2)).is_ok();
        shutdown.join().unwrap();
        let pending = service.command_shutdown_observation();
        let late = service.command_owners.spawn_admitted(
            &service.shutting_down.read(),
            "TEST_ONLY_LATE_REJECTED",
            || panic!("late task created"),
        );
        let _ = release.send(());
        let deadline = Instant::now() + Duration::from_secs(2);
        while service.command_shutdown_observation() == CommandShutdownObservation::Pending
            && Instant::now() < deadline
        {
            std::thread::yield_now();
        }
        assert!(blocked && did_close);
        assert_eq!(pending, CommandShutdownObservation::Pending);
        assert_eq!(late.unwrap_err().code, "RUN_SUPERVISOR_STOPPING");
        assert_eq!(
            service.command_shutdown_observation(),
            CommandShutdownObservation::Joined
        );
        assert!(service.command_owners.threads.lock().is_empty());
    }
    #[cfg(feature = "remote-host")]
    #[test]
    #[allow(non_snake_case)]
    fn CommandThreads_ZeroOwnersCannotBypassOriginalWorkerJoin_097() {
        let temp = tempfile::tempdir().unwrap();
        let repository =
            WorkspaceRepository::open(temp.path().join("metadata/workspace.json")).unwrap();
        let service = LaunchService::new(repository, Some(EnvMap::new()), None);
        let (release, wait) = std::sync::mpsc::channel();
        service
            .command_owners
            .threads
            .lock()
            .push(std::thread::spawn(move || {
                let _ = wait.recv_timeout(Duration::from_secs(3));
            }));
        service.begin_shutdown();
        let before = service.commands_settled_after_shutdown();
        let _ = release.send(());
        let deadline = Instant::now() + Duration::from_secs(2);
        while service
            .command_owners
            .threads
            .lock()
            .iter()
            .any(|worker| !worker.is_finished())
            && Instant::now() < deadline
        {
            std::thread::yield_now();
        }
        let after = service.commands_settled_after_shutdown();
        let observed_join = service.command_owners.threads.lock().is_empty();
        for worker in service.command_owners.threads.lock().drain(..) {
            let _ = worker.join();
        }
        assert!(!before, "counter zero bypassed the original held task");
        assert!(after && observed_join, "finished is not joined");
    }
    #[cfg(feature = "remote-host")]
    #[test]
    #[allow(non_snake_case)]
    fn CommandThreads_PanickedOriginalTaskStaysUnknownForLaterObservers_098() {
        let temp = tempfile::tempdir().unwrap();
        let repository =
            WorkspaceRepository::open(temp.path().join("metadata/workspace.json")).unwrap();
        let service = LaunchService::new(repository, Some(EnvMap::new()), None);
        service
            .command_owners
            .threads
            .lock()
            .push(std::thread::spawn(|| {
                panic!("TEST_ONLY_COMMAND_OWNER_PANIC")
            }));
        service.begin_shutdown();
        let deadline = Instant::now() + Duration::from_secs(2);
        while service
            .command_owners
            .threads
            .lock()
            .iter()
            .any(|worker| !worker.is_finished())
            && Instant::now() < deadline
        {
            std::thread::yield_now();
        }
        let first = service.commands_settled_after_shutdown();
        let later = service.commands_settled_after_shutdown();
        for worker in service.command_owners.threads.lock().drain(..) {
            let _ = worker.join();
        }
        assert!(
            !first && !later,
            "a joined panic was forgotten by a later observer"
        );
    }

    #[cfg(feature = "remote-host")]
    #[test]
    #[allow(non_snake_case)]
    fn CommandShutdown_JoinedDesktopStillWaitsForOriginalCommandOwner_096() {
        use super::super::native_runtime::{HostNativeObservation, HostNativeShutdown};
        for unknown in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let repository =
                WorkspaceRepository::open(temp.path().join("metadata/workspace.json")).unwrap();
            let service = Arc::new(LaunchService::new(repository, Some(EnvMap::new()), None));
            assert!(!service.commands_settled_after_shutdown());
            let (_, mut owner) = service.admit_owned_command().unwrap();
            let supervisor = crate::run_supervisor::NativeRunSupervisor::new(Arc::new(
                crate::terminal_transport::TerminalTransports::new(),
            ));
            let native = unknown.then(|| {
                let run = RunKey {
                    run_id: "TEST_ONLY_ABSENT_COMMAND_SHUTDOWN".into(),
                    generation: 1,
                };
                supervisor
                    .begin_shutdown_owned(vec![supervisor.pin_shutdown(&run)])
                    .unwrap()
            });
            let worker = std::thread::spawn(|| {});
            let deadline = Instant::now() + Duration::from_secs(2);
            while !worker.is_finished() && Instant::now() < deadline {
                std::thread::yield_now();
            }
            let finished = worker.is_finished();
            let mut stop =
                HostNativeShutdown::from_command_worker_for_test(service, worker, native);
            let before = stop.observe(); // Joins the exact finished desktop worker.
            owner.settled = true;
            drop(owner); // This no-process owner is now positively settled.
            let after = stop.observe();
            assert!(finished);
            assert_eq!(before, HostNativeObservation::Pending);
            assert_eq!(
                after,
                if unknown {
                    HostNativeObservation::Unknown
                } else {
                    HostNativeObservation::NoRemoteNativeResources
                }
            );
        }
    }

    #[test]
    #[allow(non_snake_case)]
    fn CommandShutdown_PrecheckedCommandCannotRegisterAfterClosure_095() {
        let temp = tempfile::tempdir().unwrap();
        let repository =
            WorkspaceRepository::open(temp.path().join("metadata/workspace.json")).unwrap();
        let service = LaunchService::new(repository, Some(EnvMap::new()), None);
        // A probe's earlier current() result cannot authorize late registration.
        assert!(!*service.shutting_down.read());
        service.begin_shutdown();
        let result = service.admit_owned_command();
        let code = result.as_ref().err().map(|failure| failure.code.clone());
        // Settle the no-process fixture before the RED assertion.
        if let Ok((_, mut owner)) = result {
            owner.settled = true;
        }
        assert_eq!(code, Some("RUN_SUPERVISOR_STOPPING".into()));
        assert_eq!(*service.command_owners.active.lock(), 0);
    }

    #[test]
    #[allow(non_snake_case)]
    fn TerminalContract_OpenCodeProbePreservesEnvironmentAndNonTty_106() {
        use crate::cli::environment::build_environment;
        use crate::cli::profiles::Profile;
        use crate::cli::storage::Patch;
        let root = tempfile::tempdir().unwrap();
        let repository = WorkspaceRepository::open(root.path().join("workspace.json")).unwrap();
        let mut profile = Profile::new("terminal-probe", CliKind::Opencode);
        profile.program_path = Override::Set(crate::platform::find_executable("node").unwrap());
        let document = repository.read().unwrap();
        repository
            .apply(
                document.revision,
                Patch::Create {
                    profile: profile.clone(),
                },
            )
            .unwrap();
        let profile = repository.get_profile(&profile.id).unwrap();
        let database = root.path().join("data/opencode/opencode.db");
        std::fs::create_dir_all(database.parent().unwrap()).unwrap();
        std::fs::write(root.path().join("db"), format!("require('node:fs').writeFileSync('probe.json',JSON.stringify({{term:process.env.TERM,stdinIsTTY:!!process.stdin.isTTY,stdoutIsTTY:!!process.stdout.isTTY}}));process.stdout.write({}+'\\n')", serde_json::to_string(&database.to_string_lossy()).unwrap())).unwrap();
        let mut inherited = EnvMap::from([
            ("TERM".into(), "dumb".into()),
            (
                "XDG_DATA_HOME".into(),
                root.path().join("data").into_os_string(),
            ),
        ]);
        if let Some(value) = std::env::var_os("SystemRoot") {
            inherited.insert("SystemRoot".into(), value);
        }
        let service = LaunchService::new(repository, Some(inherited.clone()), None);
        let caller = service.registry().activate_window("main").unwrap();
        let terminal = EnvMap::from([("TERM".into(), "xterm-256color".into())]);
        let run_environment =
            build_environment(&inherited, &terminal, &profile, None, None).unwrap();
        assert_eq!(
            service
                .probe_opencode_database(&caller, &profile, root.path(), &run_environment)
                .unwrap_err()
                .code,
            "SCOPE_UNKNOWN"
        );
        assert!(!root.path().join("probe.json").exists());
        assert_eq!(
            service
                .resolve_opencode_database(
                    &caller,
                    &profile,
                    root.path(),
                    &run_environment,
                    &terminal
                )
                .unwrap()
                .output
                .trim_end(),
            database.to_str().unwrap()
        );
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.path().join("probe.json")).unwrap())
                .unwrap();
        assert_eq!(report["term"], "xterm-256color");
        assert_eq!(report["stdinIsTTY"], false);
        assert_eq!(report["stdoutIsTTY"], false);
        let original = build_environment(&inherited, &EnvMap::new(), &profile, None, None).unwrap();
        service
            .probe_opencode_database(&caller, &profile, root.path(), &original)
            .unwrap();
        let before = std::fs::read(root.path().join("probe.json")).unwrap();
        let report: serde_json::Value = serde_json::from_slice(&before).unwrap();
        assert_eq!(report["term"], "dumb");
        let mut tampered = run_environment;
        tampered.insert("UNEXPECTED_FIXTURE_VALUE".into(), "rejected".into());
        assert_eq!(
            service
                .resolve_opencode_database(&caller, &profile, root.path(), &tampered, &terminal)
                .unwrap_err()
                .code,
            "SCOPE_UNKNOWN"
        );
        assert_eq!(
            std::fs::read(root.path().join("probe.json")).unwrap(),
            before
        );
    }

    #[test]
    #[allow(non_snake_case)]
    fn CodexIdentity_FailureDiagnosticNeverLeaksPayload_085() {
        let mut failure = error("OBSERVER_PREPARE_FAILED");
        assert_eq!(identity_failure_stage(&failure), "identity-prepare");
        failure.field = Some("codexTransportRoute".into());
        assert_eq!(identity_failure_stage(&failure), "transport-route");
        failure.field = Some("codexHookConfiguration".into());
        assert_eq!(identity_failure_stage(&failure), "hook-configuration");
        for (code, field) in [
            ("raw-token-secret", "codexTransportRoute"),
            ("OBSERVER_PREPARE_FAILED", "C:/private/prompt-token-secret"),
        ] {
            failure.code = code.into();
            failure.field = Some(field.into());
            assert_eq!(identity_failure_stage(&failure), "identity-prepare");
        }
    }

    #[test]
    #[allow(non_snake_case)]
    fn Opencode_DeniedProbeCreatesNoCommandOwner_094() {
        let temp = tempfile::tempdir().unwrap();
        let repository =
            WorkspaceRepository::open(temp.path().join("metadata/workspace.json")).unwrap();
        let service = LaunchService::new(repository.clone(), Some(EnvMap::new()), None);
        let frozen = repository
            .admission()
            .freeze(&uuid::Uuid::new_v4().to_string())
            .unwrap();
        assert_eq!(
            service.admit_owned_command().err().unwrap().code,
            "HISTORY_MAINTENANCE_ACTIVE"
        );
        assert_eq!(*service.command_owners.active.lock(), 0);
        service.wait_for_commands();
        frozen.release_review().unwrap();
    }
}
