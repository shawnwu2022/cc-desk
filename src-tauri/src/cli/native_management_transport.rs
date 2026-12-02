//! Adapter from the independent management TLS lane to the original native provider.
use super::{CallerIdentity, ManagementPortfolio, NativeRuntime};
use crate::cli::{
    native_projection::{
        catalogue_history_source::RetainedHistory, service::CurrentManagementPeer,
    },
    profiles::error,
    types::WireU64,
};
use cc_desk_remote_security::{
    session_catalogue::LiveCatalogueLocator,
    session_management_channel::{
        self, ChannelError, ManagementDispatch, ManagementOutcome, ManagementRequest,
        VerifiedManagementRoute,
    },
    CancelToken, LocalIdentity, PeerPin, Unbound,
};
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::io::{AsyncRead, AsyncWrite};

/// Built by the independent desktop management owner after it consumes its
/// signed selection. The phone cannot construct or choose these backend facts.
pub(crate) struct ManagementRenameAdmission {
    pub(crate) caller: CallerIdentity,
    pub(crate) portfolio: Arc<ManagementPortfolio>,
    pub(crate) inventory_epoch: WireU64,
    pub(crate) prepare_epoch: WireU64,
    pub(crate) commit_epoch: WireU64,
    pub(crate) current_peer: CurrentManagementPeer,
    pub(crate) claude_archive_changed: Arc<dyn Fn() + Send + Sync>,
    pub(crate) workbench_references: Option<Arc<WorkbenchReferences>>,
    pub(crate) reserve_controller: Option<Arc<ReserveController>>,
}

type ReserveController = dyn Fn(
        crate::run_supervisor::NativeRunAdmission,
        [u8; 16],
        LiveCatalogueLocator,
    ) -> Result<(), crate::cli::types::SafeError>
    + Send
    + Sync;

/// Per-owner and per-device opaque navigation references. They do not grant
/// operations: an exact live record must also reappear in management inventory.
#[derive(Default)]
pub(crate) struct WorkbenchReferences {
    entries: parking_lot::Mutex<WorkbenchReferenceIndex>,
}

#[derive(Default)]
struct WorkbenchReferenceIndex {
    by_locator: BTreeMap<LiveCatalogueLocator, ([u8; 32], Instant)>,
    by_reference: BTreeMap<[u8; 32], LiveCatalogueLocator>,
}

impl WorkbenchReferences {
    pub(crate) fn prune(&self) {
        self.prune_at(Instant::now());
    }

    fn prune_at(&self, now: Instant) {
        let mut entries = self.entries.lock();
        let WorkbenchReferenceIndex {
            by_locator,
            by_reference,
        } = &mut *entries;
        by_locator.retain(|_, (reference, end)| {
            if *end > now {
                return true;
            }
            by_reference.remove(reference);
            false
        });
    }

    pub(crate) fn register(&self, locator: LiveCatalogueLocator) -> Option<[u8; 32]> {
        self.register_at(locator, Instant::now())
    }

    fn register_at(&self, locator: LiveCatalogueLocator, now: Instant) -> Option<[u8; 32]> {
        self.register_at_with(locator, now, || {
            let mut reference = [0; 32];
            reference[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
            reference[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
            reference
        })
    }

    fn register_at_with(
        &self,
        locator: LiveCatalogueLocator,
        now: Instant,
        generate: impl FnOnce() -> [u8; 32],
    ) -> Option<[u8; 32]> {
        let mut entries = self.entries.lock();
        if let Some(&(reference, end)) = entries.by_locator.get(&locator) {
            if end > now {
                return Some(reference);
            }
        } else if entries.by_locator.len() >= 512 {
            return None;
        }
        let reference = generate();
        // A candidate cannot take over another locator's reference, even when
        // issuance and expiry are concurrent.
        if entries.by_reference.contains_key(&reference) {
            return None;
        }
        if let Some((previous, _)) = entries
            .by_locator
            .insert(locator, (reference, now + Duration::from_secs(180)))
        {
            entries.by_reference.remove(&previous);
        }
        entries.by_reference.insert(reference, locator);
        Some(reference)
    }

    pub(crate) fn resolve(&self, reference: [u8; 32]) -> Option<LiveCatalogueLocator> {
        self.resolve_at(reference, Instant::now())
    }

    fn resolve_at(&self, reference: [u8; 32], now: Instant) -> Option<LiveCatalogueLocator> {
        let entries = self.entries.lock();
        let &locator = entries.by_reference.get(&reference)?;
        let &(reference_for_locator, end) = entries.by_locator.get(&locator)?;
        (reference_for_locator == reference && end > now).then_some(locator)
    }

    fn existing(&self, locator: LiveCatalogueLocator) -> Option<[u8; 32]> {
        self.existing_at(locator, Instant::now())
    }

    fn existing_at(&self, locator: LiveCatalogueLocator, now: Instant) -> Option<[u8; 32]> {
        self.entries
            .lock()
            .by_locator
            .get(&locator)
            .and_then(|(reference, end)| (*end > now).then_some(*reference))
    }
}

impl NativeRuntime {
    /// No renderer/IPC command exposes this handler. The management route
    /// owns the single lifetime and only returns a sanitized receipt.
    pub(crate) async fn serve_management_rename<S>(
        &self,
        stream: Unbound<S>,
        identity: LocalIdentity,
        pin: PeerPin,
        route: VerifiedManagementRoute,
        cancel: CancelToken,
        admission: ManagementRenameAdmission,
    ) -> Result<(), ChannelError>
    where
        S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    {
        self.binding()
            .and_then(|binding| binding.check_admitted(&admission.caller))
            .map_err(|_| ChannelError::Denied)?;
        if admission.inventory_epoch.get() >= admission.prepare_epoch.get()
            || admission.prepare_epoch.get() >= admission.commit_epoch.get()
        {
            return Err(ChannelError::Denied);
        }
        let admission = Arc::new(admission);
        let current = admission.clone();
        let preparing = admission.clone();
        let listing = admission.clone();
        let targets = Arc::new(parking_lot::Mutex::new(BTreeMap::<
            [u8; 32],
            (Arc<RetainedHistory>, [u8; 32]),
        >::new()));
        let inventory_targets = targets.clone();
        let inventory_service = self.projections.clone();
        let read = self.projections.clone();
        let write = self.projections.clone();
        let catalogue_fence = self.catalogue_fence.clone();
        let close = self.supervisor.clone();
        let run_supervisor = self.supervisor.clone();
        let launch = self.service.clone();
        let binding = self.binding().ok();
        let resume_starts = self.owned_job_starts.clone();
        session_management_channel::serve_with_inventory(
            stream,
            identity,
            pin,
            route,
            cancel,
            move |route| {
                let current = current.clone();
                async move {
                    tokio::task::spawn_blocking(move || {
                        (current.current_peer)()
                            .is_ok_and(|pair| pair == (route.phone, route.membership_binding))
                    })
                    .await
                    .unwrap_or(false)
                }
            },
            move |mode| async move {
                tokio::task::spawn_blocking(move || {
                    use cc_desk_remote_security::session_catalogue::ListMode;
                    let mut physical_rows = BTreeMap::new();
                    for source in &listing.portfolio.sources {
                        let records = inventory_service
                            .management_inventory(
                                &listing.caller,
                                source,
                                listing.inventory_epoch,
                                &listing.current_peer,
                            )
                            .map_err(|_| ChannelError::Denied)?;
                        for (mut row, physical) in records {
                            if row.archived != (mode == ListMode::Archived) {
                                continue;
                            }
                            if let Some(reference) =
                                listing.workbench_references.as_ref().and_then(|refs| {
                                    refs.existing(LiveCatalogueLocator {
                                        source: source.key(),
                                        physical,
                                    })
                                })
                            {
                                row.reference = reference;
                            }
                            physical_rows
                                .entry(physical)
                                .and_modify(|slot| *slot = None)
                                .or_insert_with(|| Some((row, source.clone())));
                            if physical_rows.len() > 512 {
                                return Err(ChannelError::Denied);
                            }
                        }
                    }
                    let mut map = inventory_targets.lock();
                    let mut rows = Vec::new();
                    for (physical, (row, source)) in physical_rows
                        .into_iter()
                        .filter_map(|(physical, found)| found.map(|record| (physical, record)))
                    {
                        if map.insert(row.reference, (source, physical)).is_some() {
                            return Err(ChannelError::Denied);
                        }
                        rows.push(row);
                    }
                    rows.sort_by(|a, b| {
                        a.archived
                            .cmp(&b.archived)
                            .then_with(|| a.title.cmp(&b.title))
                    });
                    Ok(rows)
                })
                .await
                .unwrap_or(Err(ChannelError::Unavailable))
            },
            move |request: ManagementRequest| async move {
                let (retained, physical) = targets.lock().remove(&request.reference)?;
                tokio::task::spawn_blocking(move || {
                    let grant = read
                        .prepare_remote_rename(
                            &preparing.caller,
                            &retained,
                            preparing.prepare_epoch,
                            physical,
                            request.action,
                            &preparing.current_peer,
                        )
                        .ok()?;
                    Some((grant.token(), (retained, grant, physical)))
                })
                .await
                .ok()
                .flatten()
            },
            move |(retained, grant, physical), action, token, cancel, end| async move {
                let locator = LiveCatalogueLocator {
                    source: retained.key(),
                    physical,
                };
                tokio::task::spawn_blocking(move || {
                    let _catalogue_mutation = catalogue_fence.begin_mutation();
                    let peer = admission.current_peer.clone();
                    let view_cancel = cancel.clone();
                    let fenced: CurrentManagementPeer = Arc::new(move || {
                        let open = || !cancel.is_cancelled() && tokio::time::Instant::now() < end;
                        if !open() {
                            return Err(error("REMOTE_MANAGEMENT_ROUTE_EXPIRED"));
                        }
                        let exact = peer()?;
                        if !open() {
                            return Err(error("REMOTE_MANAGEMENT_ROUTE_EXPIRED"));
                        }
                        Ok(exact)
                    });
                    let mut view = None;
                    let control = matches!(
                        action,
                        cc_desk_remote_security::session_management::ManagementAction::Control
                    );
                    let controller_prepared = std::cell::Cell::new(false);
                    if write
                        .execute_remote_rename(
                            &admission.caller,
                            &retained,
                            admission.commit_epoch,
                            grant,
                            token,
                            &action,
                            fenced.clone(),
                            || (admission.claude_archive_changed)(),
                            |receipt, check| {
                                close
                                    .as_ref()
                                    .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?
                                    .stop_from_paired_management(&admission.caller, receipt, || {
                                        check()
                                    })
                            },
                            |receipt, check| {
                                check()?;
                                let access = launch.access(&admission.caller, &receipt.run)?;
                                let original = run_supervisor
                                    .as_ref()
                                    .ok_or_else(|| error("NATIVE_RUNTIME_NOT_READY"))?
                                    .admit_remote_run(access, &receipt.run)?;
                                if control {
                                    let reserve = admission
                                        .reserve_controller
                                        .as_ref()
                                        .ok_or_else(|| error("REMOTE_HOST_AUTHORITY"))?;
                                    check()?;
                                    reserve(
                                        original,
                                        session_management_channel::control_offer_id(token),
                                        locator,
                                    )?;
                                    controller_prepared.set(true);
                                    return Ok(());
                                }
                                let live = Arc::new(move || {
                                    !view_cancel.is_cancelled() && tokio::time::Instant::now() < end
                                });
                                let source = Arc::new(move || {
                                    check().ok()?;
                                    let text = original.management_projection(live.clone()).ok()?;
                                    check().ok()?;
                                    Some(text)
                                });
                                view = Some(ManagementDispatch::Projection(source));
                                Ok(())
                            },
                            |original, request, check| {
                                use crate::cli::{
                                    output_route::OutputRoutes, run_registry::LaunchPhase,
                                };
                                let reserve = admission
                                    .reserve_controller
                                    .as_ref()
                                    .ok_or_else(|| error("REMOTE_HOST_AUTHORITY"))?;
                                let routes = OutputRoutes::new(1);
                                let binding = binding.clone();
                                let identity = admission.caller.clone();
                                let status = launch.resume_workbench_managed(
                                    &admission.caller,
                                    original,
                                    &request,
                                    |_| {
                                        routes.bind(
                                            1,
                                            Box::new(move || {
                                                binding
                                                    .as_ref()
                                                    .ok_or_else(|| error("REMOTE_HOST_AUTHORITY"))?
                                                    .check_admitted(&identity)
                                            }),
                                            || Ok(tauri::ipc::Channel::new(|_| Ok(()))),
                                        )
                                    },
                                    &resume_starts,
                                    &|| check(),
                                )?;
                                if status.phase != LaunchPhase::Running {
                                    return Err(error("REMOTE_RESUME_NOT_RUNNING"));
                                }
                                // Once the successor exists, the exited run
                                // must no longer be the current management head.
                                // Device authority remains live before handoff.
                                if fenced()? != (admission.current_peer)()? {
                                    return Err(error("REMOTE_HOST_AUTHORITY"));
                                }
                                if let Ok(access) = launch.access(&admission.caller, &status.run) {
                                    if let Some(run) =
                                        run_supervisor.as_ref().and_then(|supervisor| {
                                            supervisor.admit_remote_run(access, &status.run).ok()
                                        })
                                    {
                                        fenced()?;
                                        if reserve(
                                            run,
                                            session_management_channel::control_offer_id(token),
                                            locator,
                                        )
                                        .is_ok()
                                        {
                                            controller_prepared.set(true);
                                        }
                                    }
                                }
                                Ok(())
                            },
                        )
                        .is_ok()
                    {
                        if controller_prepared.get() {
                            ManagementOutcome::ControlPrepared.into()
                        } else {
                            view.unwrap_or_else(|| ManagementOutcome::Applied.into())
                        }
                    } else {
                        // The provider could have written before the final fence.
                        ManagementOutcome::Unknown.into()
                    }
                })
                .await
                .unwrap_or_else(|_| ManagementOutcome::Unknown.into())
            },
        )
        .await
    }
}

#[cfg(test)]
mod workbench_reference_tests {
    use super::*;

    #[test]
    fn workbench_reference_is_exact_device_source_and_expiry() {
        let a = WorkbenchReferences::default();
        let b = WorkbenchReferences::default();
        let at = Instant::now();
        let locator = LiveCatalogueLocator {
            source: [1; 32],
            physical: [3; 32],
        };
        let other_source = LiveCatalogueLocator {
            source: [2; 32],
            ..locator
        };
        let other_session = LiveCatalogueLocator {
            physical: [4; 32],
            ..locator
        };
        let reference = a.register_at(locator, at).unwrap();
        assert_eq!(a.register_at(locator, at), Some(reference));
        assert_ne!(a.register_at(other_source, at), Some(reference));
        assert_ne!(a.register_at(other_session, at), Some(reference));
        assert_ne!(b.register_at(locator, at), Some(reference));
        let expiry = at + Duration::from_secs(180);
        assert_eq!(a.existing_at(locator, expiry), None);
        assert_ne!(a.register_at(locator, expiry), Some(reference));
    }

    #[test]
    fn workbench_reference_index_keeps_expiry_prune_and_collision_consistent() {
        let refs = WorkbenchReferences::default();
        let now = Instant::now();
        let expiry = now + Duration::from_secs(180);
        let a = LiveCatalogueLocator {
            source: [1; 32],
            physical: [2; 32],
        };
        let b = LiveCatalogueLocator {
            physical: [3; 32],
            ..a
        };
        let first = [4; 32];
        let second = [5; 32];
        assert_eq!(refs.register_at_with(a, now, || first), Some(first));
        assert_eq!(refs.register_at_with(b, now, || first), None);
        assert_eq!(refs.resolve_at(first, now), Some(a));
        assert_eq!(refs.resolve_at(first, expiry), None);
        assert_eq!(refs.register_at_with(a, expiry, || second), Some(second));
        assert_eq!(refs.resolve_at(first, expiry), None);
        assert_eq!(refs.resolve_at(second, expiry), Some(a));
        refs.prune_at(expiry + Duration::from_secs(180));
        assert!(refs.entries.lock().by_reference.is_empty());
        assert!(refs.entries.lock().by_locator.is_empty());
    }
}
