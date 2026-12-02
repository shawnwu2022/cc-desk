//! The full-device workbench transport. All replies require a live host
//! authorization; neither the transport nor the verified relay proof grants it.
use crate::catalogue_read_channel::{ReadError, bounded, receive, require_current, send};
use crate::owner_clock::Instant;
use crate::session_catalogue::{
    DisplayLifecycle, DisplayRow, ListMode, MAX_CATALOGUE_CANDIDATES, valid_display_fields,
};
use crate::workspace_display::{
    MAX_WORKSPACE_SNAPSHOT_BYTES, WorkspaceProjectRow, decode_project_snapshot,
    encode_project_snapshot,
};
use crate::workspace_display::{ProjectDisplayAlias, WorkspaceProvider};
use crate::workspace_read_channel::WorkspacePair;
use crate::workspace_rendezvous::VerifiedWorkbenchReady;
use crate::{CancelToken, LocalIdentity, PeerPin, Role, Unbound};
use serde::{Deserialize, Serialize};
use std::{future::Future, sync::Arc, time::Duration};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};

const ALPN: &[u8] = b"cc-desk-device-workbench/1";
const LIMIT: Duration = Duration::from_secs(20);
pub const IDLE_BUDGET: Duration = LIMIT;
const MAX_SESSION_BYTES: usize = 1024 * 1024;
const COMPLETE: &[u8] = b"ok";
const RECEIVED: &[u8] = b"received";
const OVERVIEW_READY: &[u8] = b"ready";
const OVERVIEW_PREPARING: &[u8] = b"preparing";

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum Query {
    Overview { sessions: ListMode },
    Finish,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Overview {
    pub projects: Vec<WorkspaceProjectRow>,
    pub sessions: Vec<WorkbenchSession>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchSession {
    pub lifecycle: DisplayLifecycle,
    pub title: String,
    /// Navigation reference for a currently visible, desktop-owned action row.
    /// The desktop must separately resolve and authorize the action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<[u8; 32]>,
    /// A read-only navigation reference; never accepted by a management route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_reference: Option<[u8; 32]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<WorkspaceProvider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity_ms: Option<i64>,
}

impl From<DisplayRow> for WorkbenchSession {
    fn from(row: DisplayRow) -> Self {
        Self {
            lifecycle: row.lifecycle,
            title: row.title,
            reference: None,
            history_reference: None,
            provider: None,
            project_label: None,
            activity_ms: None,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Sessions {
    mode: ListMode,
    rows: Vec<WorkbenchSession>,
}

fn valid_sessions(mode: ListMode, rows: &[WorkbenchSession]) -> bool {
    let mut refs = std::collections::BTreeSet::new();
    rows.len() <= MAX_CATALOGUE_CANDIDATES
        && rows.iter().all(|row| {
            valid_display_fields(mode, row.lifecycle, &row.title)
                && row.reference.is_none_or(|reference| {
                    mode == ListMode::Sessions
                        && matches!(
                            row.lifecycle,
                            DisplayLifecycle::Open | DisplayLifecycle::Closed
                        )
                        && reference != [0; 32]
                        && refs.insert(reference)
                })
                && row.project_label.as_deref().is_none_or(|label| {
                    row.provider.is_some() && ProjectDisplayAlias::is_valid(label)
                })
                && row
                    .activity_ms
                    .is_none_or(|time| (946684800000..=253402300799999).contains(&time))
                && row
                    .history_reference
                    .is_none_or(|reference| reference != [0; 32] && refs.insert(reference))
        })
}

/// Validated, bounded project frame for one desktop catalogue revision.
#[derive(Clone, PartialEq, Eq)]
pub struct PreparedProjects(Arc<[u8]>);

impl PreparedProjects {
    pub fn encode(rows: &[WorkspaceProjectRow]) -> Result<Self, ReadError> {
        encode_project_snapshot(rows)
            .map(|bytes| Self(bytes.into()))
            .map_err(|_| ReadError::InvalidMessage)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

pub async fn serve<S, Auth, P, Sess>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    pair: WorkspacePair,
    mut cancel: CancelToken,
    current: impl Fn(WorkspacePair) -> Auth,
    projects: impl FnOnce() -> P,
    sessions: impl FnOnce(ListMode) -> Sess,
) -> Result<(), ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    Auth: Future<Output = bool>,
    P: Future<Output = Result<PreparedProjects, ReadError>>,
    Sess: Future<Output = Result<Vec<WorkbenchSession>, ReadError>>,
{
    if identity.role() != Role::Host
        || identity.endpoint_id() != pair.host
        || pin.endpoint_id() != pair.phone
    {
        return Err(ReadError::Denied);
    }
    let end = Instant::now() + LIMIT;
    require_current(end, &mut cancel, current(pair)).await?;
    let mut channel = crate::tls::accept_protocol(
        io,
        identity,
        pin,
        crate::MAX_HANDSHAKE_BUDGET,
        cancel.clone(),
        ALPN,
    )
    .await
    .map_err(|_| ReadError::Transport)?;
    if channel._context != (Role::Host, pair.host, Role::Client, pair.phone) {
        return Err(ReadError::Denied);
    }
    let request = bounded(end, &mut cancel, receive(&mut channel._io, 256)).await?;
    let Ok(Query::Overview { sessions: mode }) = serde_json::from_slice(&request) else {
        return Err(ReadError::InvalidMessage);
    };
    require_current(end, &mut cancel, current(pair)).await?;
    let payload = async {
        let projects = bounded(end, &mut cancel, projects()).await?;
        require_current(end, &mut cancel, current(pair)).await?;
        let rows = bounded(end, &mut cancel, sessions(mode)).await?;
        if !valid_sessions(mode, &rows) {
            return Err(ReadError::InvalidMessage);
        }
        let sessions =
            serde_json::to_vec(&Sessions { mode, rows }).map_err(|_| ReadError::InvalidMessage)?;
        if sessions.len() > MAX_SESSION_BYTES {
            return Err(ReadError::InvalidMessage);
        }
        Ok((projects, sessions))
    }
    .await;
    require_current(end, &mut cancel, current(pair)).await?;
    match payload {
        Ok((projects, sessions)) => {
            bounded(end, &mut cancel, send(&mut channel._io, OVERVIEW_READY)).await?;
            require_current(end, &mut cancel, current(pair)).await?;
            bounded(
                end,
                &mut cancel,
                send(&mut channel._io, projects.as_bytes()),
            )
            .await?;
            require_current(end, &mut cancel, current(pair)).await?;
            bounded(end, &mut cancel, send(&mut channel._io, &sessions)).await?;
        }
        Err(ReadError::Preparing) => {
            bounded(end, &mut cancel, send(&mut channel._io, OVERVIEW_PREPARING)).await?;
        }
        Err(error) => return Err(error),
    }
    let finish = bounded(end, &mut cancel, receive(&mut channel._io, 256)).await?;
    if !matches!(serde_json::from_slice(&finish), Ok(Query::Finish)) {
        return Err(ReadError::InvalidMessage);
    }
    require_current(end, &mut cancel, current(pair)).await?;
    bounded(end, &mut cancel, send(&mut channel._io, COMPLETE)).await?;
    let receipt = bounded(end, &mut cancel, receive(&mut channel._io, RECEIVED.len())).await?;
    if receipt != RECEIVED {
        return Err(ReadError::InvalidMessage);
    }
    Ok(())
}

/// Opens the workbench ALPN only with a new-lane ready proof for this exact
/// current endpoint pair and tunnel. An old project or catalogue proof cannot
/// construct VerifiedWorkbenchReady.
pub async fn fetch_verified<S>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    tunnel: [u8; 16],
    ready: VerifiedWorkbenchReady,
    cancel: CancelToken,
    mode: ListMode,
) -> Result<Overview, ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let pair = WorkspacePair {
        host: pin.endpoint_id(),
        phone: identity.endpoint_id(),
    };
    let remaining = ready.admit(pair, tunnel).ok_or(ReadError::Denied)?;
    fetch_on_admitted_route(io, identity, pin, pair, cancel, mode, remaining).await
}

async fn fetch_on_admitted_route<S>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    pair: WorkspacePair,
    mut cancel: CancelToken,
    mode: ListMode,
    remaining: Duration,
) -> Result<Overview, ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    if identity.role() != Role::Client
        || identity.endpoint_id() != pair.phone
        || pin.endpoint_id() != pair.host
    {
        return Err(ReadError::Denied);
    }
    let budget = remaining.min(LIMIT);
    if budget.is_zero() {
        return Err(ReadError::Timeout);
    }
    let end = Instant::now() + budget;
    let mut channel = crate::tls::connect_protocol(
        io,
        identity,
        pin,
        budget.min(crate::MAX_HANDSHAKE_BUDGET),
        cancel.clone(),
        ALPN,
    )
    .await
    .map_err(|_| ReadError::Transport)?;
    if channel._context != (Role::Client, pair.phone, Role::Host, pair.host) {
        return Err(ReadError::Denied);
    }
    let query = serde_json::to_vec(&Query::Overview { sessions: mode })
        .map_err(|_| ReadError::InvalidMessage)?;
    bounded(end, &mut cancel, send(&mut channel._io, &query)).await?;
    let status = bounded(
        end,
        &mut cancel,
        receive(&mut channel._io, OVERVIEW_PREPARING.len()),
    )
    .await?;
    let overview = match status.as_slice() {
        OVERVIEW_READY => {
            let bytes = bounded(
                end,
                &mut cancel,
                receive(&mut channel._io, MAX_WORKSPACE_SNAPSHOT_BYTES),
            )
            .await?;
            let projects =
                decode_project_snapshot(&bytes).map_err(|_| ReadError::InvalidMessage)?;
            let bytes = bounded(
                end,
                &mut cancel,
                receive(&mut channel._io, MAX_SESSION_BYTES),
            )
            .await?;
            let sessions: Sessions =
                serde_json::from_slice(&bytes).map_err(|_| ReadError::InvalidMessage)?;
            if sessions.mode != mode || !valid_sessions(mode, &sessions.rows) {
                return Err(ReadError::InvalidMessage);
            }
            Ok(Overview {
                projects,
                sessions: sessions.rows,
            })
        }
        OVERVIEW_PREPARING => Err(ReadError::Preparing),
        _ => return Err(ReadError::InvalidMessage),
    };
    let finish = serde_json::to_vec(&Query::Finish).map_err(|_| ReadError::InvalidMessage)?;
    bounded(end, &mut cancel, send(&mut channel._io, &finish)).await?;
    let ack = bounded(end, &mut cancel, receive(&mut channel._io, COMPLETE.len())).await?;
    if ack != COMPLETE {
        return Err(ReadError::InvalidMessage);
    }
    bounded(end, &mut cancel, send(&mut channel._io, RECEIVED)).await?;
    bounded(end, &mut cancel, async {
        match channel._io.read(&mut [0]).await {
            Ok(0) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(()),
            Ok(_) => Err(ReadError::InvalidMessage),
            Err(_) => Err(ReadError::Transport),
        }
    })
    .await?;
    overview
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace_display::{WorkspaceProvider, project_display_rows};
    use crate::{P256Spki, session_catalogue::DisplayLifecycle};
    use std::{cell::Cell, future::ready};

    #[test]
    fn workbench_alias_needs_verified_provider_and_cannot_be_a_path() {
        let mut row = WorkbenchSession::from(DisplayRow {
            lifecycle: DisplayLifecycle::Closed,
            title: "Project help".into(),
        });
        row.project_label = Some("Demo".into());
        assert!(!valid_sessions(
            ListMode::Sessions,
            std::slice::from_ref(&row)
        ));
        row.provider = Some(WorkspaceProvider::Claude);
        assert!(valid_sessions(
            ListMode::Sessions,
            std::slice::from_ref(&row)
        ));
        for label in ["C:\\a", "../a", "..", "unsafe:label", "        "] {
            row.project_label = Some(label.into());
            assert!(!valid_sessions(
                ListMode::Sessions,
                std::slice::from_ref(&row)
            ));
        }
    }

    fn identity(role: Role, fixture: bool) -> (LocalIdentity, PeerPin) {
        let (key, bytes) = crate::test_identities::identity(fixture, false);
        let public = P256Spki::new(&bytes).unwrap();
        (
            LocalIdentity::new(role, public.clone(), key.key.clone()).unwrap(),
            PeerPin::new(role, public),
        )
    }

    #[tokio::test]
    async fn one_authenticated_connection_reads_both_views_or_nothing_if_revoked() {
        for (revoke, preparing, mode) in [
            (false, false, ListMode::Sessions),
            (true, false, ListMode::Sessions),
            (false, true, ListMode::Sessions),
            (false, false, ListMode::Archived),
        ] {
            let (host, host_pin) = identity(Role::Host, false);
            let (phone, phone_pin) = identity(Role::Client, true);
            let pair = WorkspacePair {
                host: host.endpoint_id(),
                phone: phone.endpoint_id(),
            };
            let (a, b) = tokio::io::duplex(8192);
            let (_h, hc) = crate::cancellation();
            let (_c, cc) = crate::cancellation();
            let current = Cell::new(true);
            let projects =
                project_display_rows([("Fixture", &[WorkspaceProvider::Codex][..])]).unwrap();
            let sessions = vec![WorkbenchSession {
                title: "Fixture session".into(),
                reference: (mode == ListMode::Sessions).then_some([3; 32]),
                history_reference: Some([4; 32]),
                provider: Some(WorkspaceProvider::Codex),
                project_label: Some("Demo".into()),
                activity_ms: Some(1796040000000),
                lifecycle: if mode == ListMode::Archived {
                    DisplayLifecycle::History
                } else {
                    DisplayLifecycle::Open
                },
            }];
            let (host, phone) = tokio::join!(
                serve(
                    Unbound::new(a),
                    host,
                    phone_pin,
                    pair,
                    hc,
                    |seen| ready(seen == pair && current.get()),
                    || ready(PreparedProjects::encode(&projects)),
                    |requested| {
                        assert_eq!(requested, mode);
                        current.set(!revoke);
                        ready(if preparing {
                            Err(ReadError::Preparing)
                        } else {
                            Ok(sessions.clone())
                        })
                    },
                ),
                fetch_on_admitted_route(Unbound::new(b), phone, host_pin, pair, cc, mode, LIMIT),
            );
            if revoke {
                assert_eq!(host, Err(ReadError::Denied));
                assert_eq!(phone, Err(ReadError::Transport));
            } else if preparing {
                assert_eq!(host, Ok(()));
                assert_eq!(phone, Err(ReadError::Preparing));
            } else {
                assert_eq!(host, Ok(()));
                assert_eq!(phone, Ok(Overview { projects, sessions }));
            }
        }
    }
}
