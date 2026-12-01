//! Verified desktop setup IPC, independently authenticated to the existing
//! privileged native document. No session selection and no credentials cross
//! the renderer boundary. A successful setup proof isn't a data capability.
#[path = "remote_native_observer_enrollment_provisioning.rs"]
mod provisioning;
use super::{
    control::{verify_configured_host, ControlFailure},
    decode,
    owner::{DeviceTarget, Operation, OwnerService, Pending, Snapshot},
    setup::{OperatorHostProfileInput, PublicRegistrationMetadata, TrustedHostProfile},
    HostEpochs, PairingChoice,
};
use crate::cli::{native_runtime::NativeRuntime, profiles::error, types::SafeError};
use cc_desk_remote_record::appbind::CanonicalOrigin;
use cc_desk_remote_transport::wss::{ConnectError, EnrollmentError, HostEnrollmentResponse};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::Read,
    net::SocketAddr,
    os::windows::fs::MetadataExt,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tauri::{ipc::Request, Manager, State, Webview};

// 四项控制会话连同完整设备身份可超过通用文档请求的 1 KiB。
const ENROLLMENT_REQUEST_LIMIT: usize = 2048;

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Action {
    Provision {
        endpoint: String,
    },
    Available,
    Resume,
    Verify {
        endpoint: String,
    },
    PublicRegistration {
        endpoint: String,
    },
    Current {
        ticket: String,
    },
    Create {
        ticket: String,
        minutes: u16,
    },
    Cancel {
        ticket: String,
        invite_id: String,
    },
    Reject {
        ticket: String,
        target: Pending,
    },
    Approve {
        ticket: String,
        target: Pending,
        scope_choice_id: Option<String>,
        #[serde(default)]
        share_ordinary: bool,
    },
    ApproveFullAccess {
        ticket: String,
        target: Pending,
    },
    UpgradeFullAccess {
        ticket: String,
        target: DeviceTarget,
    },
    Revoke {
        ticket: String,
        target: DeviceTarget,
    },
    StartSharing {
        ticket: String,
        target: DeviceTarget,
        runs: Vec<ShareRun>,
    },
    StartCatalogueRead {
        ticket: String,
        target: DeviceTarget,
        scope: crate::cli::native_projection::wire::ScopeTarget,
        mode: Option<cc_desk_remote_security::session_catalogue::ListMode>,
    },
    StartOrdinaryCatalogueRead {
        ticket: String,
        target: DeviceTarget,
    },
    StartWorkspaceRead {
        ticket: String,
        target: DeviceTarget,
    },
    StartManagement {
        ticket: String,
        target: DeviceTarget,
    },
    StopSharing {
        ticket: String,
    },
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ShareRun {
    run_id: String,
    generation: u32,
    label: String,
    role: Option<cc_desk_remote_record::grant::DataRole>,
}
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Reply {
    Available,
    ProfileRequired,
    RelayAuthorizationRequired,
    Verified {
        ticket: String,
        endpoint: String,
    },
    Snapshot {
        snapshot: Snapshot,
    },
    Resumed {
        ticket: String,
        endpoint: String,
        snapshot: Snapshot,
    },
    Declined,
    PublicRegistration {
        metadata: PublicRegistrationMetadata,
    },
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FileProfile {
    version: u8,
    profile_id: String,
    profile_revision: u64,
    endpoint_name: String,
    endpoint_spki: String,
    relay_name: String,
    relay_spki: String,
    relay_id: String,
    relay_origin: CanonicalOrigin,
    socket_address: Option<SocketAddr>,
    host_key_epoch: u64,
    client_key_epoch: u64,
    policy_epoch: u64,
    issuer_epoch: u64,
}

fn configured_profile(
    dir: PathBuf,
    endpoint: Option<&str>,
) -> Result<Option<(Arc<TrustedHostProfile>, Option<SocketAddr>)>, SafeError> {
    let missing = || error("REMOTE_PAIRING_SETUP_REQUIRED");
    let load = || -> Result<Option<(Arc<TrustedHostProfile>, Option<SocketAddr>)>, SafeError> {
        const MAX_BYTES: u64 = 4096;
        const REPARSE_POINT: u32 = 0x400;
        let path = dir.join("native-observer-relay-v1.json");
        let stored = provisioning::read_profile(&dir).map_err(|_| missing())?;
        let bytes = if let Some(stored) = stored {
            stored
        } else {
            // Cold recovery accepts only the previously provisioned sealed
            // profile. Legacy files still require an interactive Verify.
            if endpoint.is_none() {
                return Ok(None);
            }
            let meta = match fs::symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(_) => return Err(missing()),
            };
            if !meta.is_file()
                || meta.file_attributes() & REPARSE_POINT != 0
                || meta.len() > MAX_BYTES
            {
                return Err(missing());
            }
            let mut bytes = Vec::new();
            let file = File::open(&path).map_err(|_| missing())?;
            if !file.metadata().map_err(|_| missing())?.is_file() {
                return Err(missing());
            }
            file.take(MAX_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| missing())?;
            if bytes.len() > MAX_BYTES as usize {
                return Err(missing());
            }
            bytes
        };
        let selected: FileProfile = serde_json::from_slice(&bytes).map_err(|_| missing())?;
        let url = url::Url::parse(selected.relay_origin.as_str()).map_err(|_| missing())?;
        if selected.version != 1
            || selected.socket_address.is_some_and(|a| {
                a.ip().is_unspecified() || url.port_or_known_default() != Some(a.port())
            })
        {
            return Err(missing());
        }
        let configured_endpoint = endpoint
            .unwrap_or(selected.relay_origin.as_str())
            .to_owned();
        let input = OperatorHostProfileInput {
            profile_id: decode(&selected.profile_id).map_err(|_| missing())?,
            revision: selected.profile_revision,
            endpoint_name: selected.endpoint_name,
            relay_name: selected.relay_name,
            endpoint_spki: decode(&selected.endpoint_spki).map_err(|_| missing())?,
            relay_spki: decode(&selected.relay_spki).map_err(|_| missing())?,
            relay_id: decode(&selected.relay_id).map_err(|_| missing())?,
            origin: selected.relay_origin,
            epochs: HostEpochs {
                host_key: selected.host_key_epoch,
                client_key: selected.client_key_epoch,
                policy: selected.policy_epoch,
                issuer: selected.issuer_epoch,
            },
        };
        let profile = TrustedHostProfile::from_operator(input, &configured_endpoint)
            .map_err(|_| missing())?;
        Ok(Some((Arc::new(profile), selected.socket_address)))
    };
    load()
}

#[tauri::command]
pub(crate) async fn remote_native_observer_setup(
    webview: Webview,
    request: Request<'_>,
    runtime: State<'_, Arc<NativeRuntime>>,
    owner_service: State<'_, OwnerService>,
    host_service: State<'_, Arc<crate::remote_host::RemoteHostService>>,
) -> Result<Reply, SafeError> {
    let (binding, caller, action) = runtime.admit_host_document_with_limit::<Action, _>(
        &webview,
        request.headers(),
        request.body(),
        ENROLLMENT_REQUEST_LIMIT,
    )?;
    let app = webview.app_handle();
    let window = webview.window();
    let action = match action {
        Action::Available => return Ok(Reply::Available),
        Action::Resume => {
            if owner_service.needs_cold_recovery() {
                let dir = app
                    .path()
                    .app_config_dir()
                    .map_err(|_| error("REMOTE_PAIRING_SETUP_REQUIRED"))?;
                let read_dir = dir.clone();
                let configured =
                    tokio::task::spawn_blocking(move || configured_profile(read_dir, None))
                        .await
                        .map_err(|_| error("REMOTE_PAIRING_SETUP_REQUIRED"))??;
                let Some((profile, address)) = configured else {
                    return Ok(Reply::ProfileRequired);
                };
                binding.check_admitted(&caller)?;
                let address = match address {
                    Some(address) => address,
                    None => provisioning::resolve(profile.endpoint()).await?,
                };
                if !owner_service
                    .recover_cold(
                        &binding,
                        caller.clone(),
                        profile,
                        address,
                        dir,
                        runtime.inner().clone(),
                        host_service.inner().clone(),
                        &window,
                    )
                    .await?
                {
                    return Ok(Reply::ProfileRequired);
                }
            }
            let (ticket, endpoint, snapshot) =
                owner_service.resume(&caller, &binding, &window).await?;
            return Ok(Reply::Resumed {
                ticket,
                endpoint,
                snapshot,
            });
        }
        Action::Current { ticket } => {
            let owner = owner_service.get_for_retirement(&ticket, &caller, &binding)?;
            return owner
                .current_and_restore_workbench(&window)
                .await
                .map(|snapshot| Reply::Snapshot { snapshot });
        }
        Action::Create { ticket, minutes } if matches!(minutes, 1 | 5 | 10) => {
            return run_owner(
                &owner_service,
                &ticket,
                &caller,
                &binding,
                app,
                &window,
                Operation::Create(minutes * 60),
            )
            .await;
        }
        Action::Cancel { ticket, invite_id } => {
            return run_owner(
                &owner_service,
                &ticket,
                &caller,
                &binding,
                app,
                &window,
                Operation::Cancel(invite_id),
            )
            .await;
        }
        Action::Reject { ticket, target } => {
            return run_owner(
                &owner_service,
                &ticket,
                &caller,
                &binding,
                app,
                &window,
                Operation::Reject(target),
            )
            .await;
        }
        Action::Approve {
            ticket,
            target,
            scope_choice_id: None,
            share_ordinary,
        } => {
            return run_owner(
                &owner_service,
                &ticket,
                &caller,
                &binding,
                app,
                &window,
                Operation::Approve(target, PairingChoice::ReadOnly { share_ordinary }),
            )
            .await;
        }
        Action::ApproveFullAccess { ticket, target } => {
            return run_owner(
                &owner_service,
                &ticket,
                &caller,
                &binding,
                app,
                &window,
                Operation::Approve(target, PairingChoice::FullAccess),
            )
            .await;
        }
        Action::StartSharing {
            ticket,
            target,
            runs,
        } => {
            if runs.is_empty() || runs.len() > 4 {
                return Err(error("REMOTE_PAIRING_LOCKED"));
            }
            let owner = owner_service.get(&ticket, &caller, &binding)?;
            let targets = runs
                .into_iter()
                .map(|r| {
                    Ok(super::shares::Target {
                        run: runtime.admit_owner_share_run(&caller, r.run_id, r.generation)?,
                        label: r.label,
                        role: r
                            .role
                            .unwrap_or(cc_desk_remote_record::grant::DataRole::Observer),
                    })
                })
                .collect::<Result<Vec<_>, SafeError>>()?;
            return owner
                .start_sharing(target, targets, app, &window)
                .await
                .map(|snapshot| Reply::Snapshot { snapshot });
        }
        Action::StartCatalogueRead {
            ticket,
            target,
            scope,
            mode,
        } => {
            let owner = owner_service.get(&ticket, &caller, &binding)?;
            return owner
                .start_catalogue_read(
                    target,
                    scope,
                    mode.unwrap_or(cc_desk_remote_security::session_catalogue::ListMode::Sessions),
                    app,
                    &window,
                )
                .await
                .map(|snapshot| Reply::Snapshot { snapshot });
        }
        Action::StartOrdinaryCatalogueRead { ticket, target } => {
            let owner = owner_service.get(&ticket, &caller, &binding)?;
            return owner
                .start_ordinary_catalogue_read(target, app, &window)
                .await
                .map(|snapshot| Reply::Snapshot { snapshot });
        }
        Action::StartWorkspaceRead { ticket, target } => {
            let owner = owner_service.get(&ticket, &caller, &binding)?;
            return owner
                .start_workspace_read(target, app, &window)
                .await
                .map(|snapshot| Reply::Snapshot { snapshot });
        }
        Action::StartManagement { ticket, target } => {
            let owner = owner_service.get(&ticket, &caller, &binding)?;
            return owner
                .start_management_rename(target, app, &window)
                .await
                .map(|snapshot| Reply::Snapshot { snapshot });
        }
        Action::StopSharing { ticket } => {
            let owner = owner_service.get_for_retirement(&ticket, &caller, &binding)?;
            return owner
                .stop_sharing()
                .await
                .map(|snapshot| Reply::Snapshot { snapshot });
        }
        Action::UpgradeFullAccess { ticket, target } => {
            let owner = owner_service.get(&ticket, &caller, &binding)?;
            return owner
                .upgrade_existing(target, app, &window)
                .await
                .map(|snapshot| Reply::Snapshot { snapshot });
        }
        Action::Revoke { ticket, target } => {
            let owner = owner_service.get_for_retirement(&ticket, &caller, &binding)?;
            return owner
                .revoke_existing(target, app, &window)
                .await
                .map(|snapshot| Reply::Snapshot { snapshot });
        }
        action @ (Action::Verify { .. }
        | Action::PublicRegistration { .. }
        | Action::Provision { .. }) => action,
        _ => return Err(error("REMOTE_PAIRING_LOCKED")),
    };
    let endpoint = match &action {
        Action::Verify { endpoint }
        | Action::PublicRegistration { endpoint }
        | Action::Provision { endpoint } => endpoint.clone(),
        _ => return Err(error("REMOTE_PAIRING_LOCKED")),
    };
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|_| error("REMOTE_PAIRING_SETUP_REQUIRED"))?;
    if matches!(action, Action::Provision { .. }) {
        return provisioning::provision(app, &window, binding, caller, dir, &endpoint).await;
    }
    let install_dir = dir.clone();
    let selected = tokio::task::spawn_blocking(move || configured_profile(dir, Some(&endpoint)))
        .await
        .map_err(|_| error("REMOTE_PAIRING_SETUP_REQUIRED"))?;
    let (profile, address) = match selected {
        Ok(Some(profile)) => profile,
        Ok(None) | Err(_) => return Ok(Reply::ProfileRequired),
    };
    binding.check_admitted(&caller)?;
    let wait_end = Instant::now() + Duration::from_secs(30);
    match action {
        Action::Verify { .. } => {
            let address = match address {
                Some(a) => a,
                None => provisioning::resolve(profile.endpoint()).await?,
            };
            let approval = profile
                .clone()
                .show_setup(app, &window)
                .map_err(|_| error("REMOTE_PAIRING_SETUP_BUSY"))?;
            while Instant::now() < wait_end && approval.pending() {
                binding.check_admitted(&caller)?;
                match verify_configured_host(&approval, address).await {
                    Ok(None) => tokio::time::sleep(Duration::from_millis(25)).await,
                    Ok(Some(HostEnrollmentResponse::List { .. })) => {
                        binding.check_admitted(&caller)?;
                        let (ticket, endpoint) = owner_service
                            .install(
                                &binding,
                                caller,
                                profile,
                                address,
                                install_dir,
                                runtime.inner().clone(),
                                host_service.inner().clone(),
                            )
                            .await?;
                        return Ok(Reply::Verified { ticket, endpoint });
                    }
                    Err(ControlFailure::Relay(EnrollmentError::Connection(
                        ConnectError::Admission,
                    )))
                    | Err(ControlFailure::Relay(EnrollmentError::Rejected)) => {
                        binding.check_admitted(&caller)?;
                        return Ok(Reply::RelayAuthorizationRequired);
                    }
                    _ => return Err(error("REMOTE_PAIRING_SETUP_FAILED")),
                }
            }
            approval.cancel();
            Ok(Reply::Declined)
        }
        Action::PublicRegistration { .. } => {
            let approval = profile
                .show_public_metadata(app, &window)
                .map_err(|_| error("REMOTE_PAIRING_SETUP_BUSY"))?;
            while Instant::now() < wait_end && approval.pending() {
                binding.check_admitted(&caller)?;
                if let Some(metadata) = approval.take() {
                    return Ok(Reply::PublicRegistration { metadata });
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            approval.cancel();
            Ok(Reply::Declined)
        }
        _ => Err(error("REMOTE_PAIRING_LOCKED")),
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_owner(
    service: &OwnerService,
    ticket: &str,
    caller: &crate::cli::snapshot::CallerIdentity,
    binding: &Arc<crate::cli::document::DocumentBinding<crate::cli::launch_service::NativeRun>>,
    app: &tauri::AppHandle,
    window: &tauri::Window,
    operation: Operation,
) -> Result<Reply, SafeError> {
    let owner = service.get(ticket, caller, binding)?;
    owner
        .execute(operation, app, window)
        .await
        .map(|snapshot| Reply::Snapshot { snapshot })
}
