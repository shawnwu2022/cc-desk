//! One-shot project display exchange. The caller owns consent and route admission.
//! No endpoint is registered by this module.
use crate::catalogue_read_channel::{ReadError, bounded, receive, require_current, send};
use crate::owner_clock::Instant;
use crate::workspace_display::{
    MAX_WORKSPACE_SNAPSHOT_BYTES, WorkspaceProjectRow, decode_project_snapshot,
    encode_project_snapshot,
};
use crate::{CancelToken, LocalIdentity, PeerPin, Role, Unbound};
use std::{future::Future, time::Duration};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const ALPN: &[u8] = b"cc-desk-workspace-read/1";
const REQUEST: &[u8] = b"projects";
const ACK: u8 = 1;
const LIMIT: Duration = Duration::from_secs(10);

/// Exact endpoint IDs from the local project-specific pairing receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkspacePair {
    pub host: [u8; 32],
    pub phone: [u8; 32],
}

pub async fn serve<S, F, A>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    pair: WorkspacePair,
    mut cancel: CancelToken,
    project_consent_current: impl Fn(WorkspacePair) -> A,
    list: impl FnOnce() -> F,
) -> Result<(), ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    F: Future<Output = Result<Vec<WorkspaceProjectRow>, ReadError>>,
    A: Future<Output = bool>,
{
    let end = Instant::now() + LIMIT;
    if identity.role() != Role::Host
        || identity.endpoint_id() != pair.host
        || pin.endpoint_id() != pair.phone
    {
        return Err(ReadError::Denied);
    }
    require_current(end, &mut cancel, project_consent_current(pair)).await?;
    let mut channel = crate::tls::accept_protocol(io, identity, pin, LIMIT, cancel.clone(), ALPN)
        .await
        .map_err(|_| ReadError::Transport)?;
    if channel._context != (Role::Host, pair.host, Role::Client, pair.phone) {
        return Err(ReadError::Denied);
    }
    let request = bounded(end, &mut cancel, receive(&mut channel._io, REQUEST.len())).await?;
    if request != REQUEST {
        return Err(ReadError::InvalidMessage);
    }
    require_current(end, &mut cancel, project_consent_current(pair)).await?;
    let rows = bounded(end, &mut cancel, async { list().await }).await?;
    let bytes = encode_project_snapshot(&rows).map_err(|_| ReadError::InvalidMessage)?;
    require_current(end, &mut cancel, project_consent_current(pair)).await?;
    bounded(end, &mut cancel, send(&mut channel._io, &bytes)).await?;
    bounded(end, &mut cancel, async {
        match channel._io.read_u8().await {
            Ok(ACK) => Ok(()),
            Ok(_) => Err(ReadError::InvalidMessage),
            Err(_) => Err(ReadError::Transport),
        }
    })
    .await
}

/// Starts no read until the current host's signed readiness matches this tunnel
/// and these exact keys. The proof owns the original (nonrenewable) deadline.
pub async fn fetch_verified<S>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    tunnel: [u8; 16],
    ready: crate::workspace_rendezvous::VerifiedWorkspaceReady,
    cancel: CancelToken,
) -> Result<Vec<WorkspaceProjectRow>, ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let pair = WorkspacePair {
        host: pin.endpoint_id(),
        phone: identity.endpoint_id(),
    };
    let remaining = ready.admit(pair, tunnel).ok_or(ReadError::Denied)?;
    fetch_on_admitted_route(io, identity, pin, pair, cancel, remaining).await
}

/// Use only on a project-specific route verified by the phone's local pairing owner.
/// The caller supplies the remaining lifetime of that route, not a fresh lease.
async fn fetch_on_admitted_route<S>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    pair: WorkspacePair,
    mut cancel: CancelToken,
    remaining: Duration,
) -> Result<Vec<WorkspaceProjectRow>, ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    if identity.role() != Role::Client
        || identity.endpoint_id() != pair.phone
        || pin.endpoint_id() != pair.host
    {
        return Err(ReadError::Denied);
    }
    let limit = remaining.min(LIMIT);
    if limit.is_zero() {
        return Err(ReadError::Timeout);
    }
    let end = Instant::now() + limit;
    let mut channel = crate::tls::connect_protocol(io, identity, pin, limit, cancel.clone(), ALPN)
        .await
        .map_err(|_| ReadError::Transport)?;
    if channel._context != (Role::Client, pair.phone, Role::Host, pair.host) {
        return Err(ReadError::Denied);
    }
    bounded(end, &mut cancel, send(&mut channel._io, REQUEST)).await?;
    let frame = bounded(
        end,
        &mut cancel,
        receive(&mut channel._io, MAX_WORKSPACE_SNAPSHOT_BYTES),
    )
    .await?;
    let rows = decode_project_snapshot(&frame).map_err(|_| ReadError::InvalidMessage)?;
    bounded(end, &mut cancel, async {
        channel
            ._io
            .write_u8(ACK)
            .await
            .map_err(|_| ReadError::Transport)?;
        channel
            ._io
            .flush()
            .await
            .map_err(|_| ReadError::Transport)?;
        match channel._io.read(&mut [0]).await {
            Ok(0) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(()),
            Ok(_) => Err(ReadError::InvalidMessage),
            Err(_) => Err(ReadError::Transport),
        }
    })
    .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::P256Spki;
    use crate::workspace_display::{WorkspaceProvider, project_display_rows};
    use std::{cell::Cell, future::ready};

    fn identity(role: Role, fixture: bool) -> (LocalIdentity, PeerPin) {
        let (key, bytes) = crate::test_identities::identity(fixture, false);
        let public = P256Spki::new(&bytes).unwrap();
        (
            LocalIdentity::new(role, public.clone(), key.key.clone()).unwrap(),
            PeerPin::new(role, public),
        )
    }

    #[tokio::test]
    async fn admitted_pair_receives_snapshot_and_revoked_pair_gets_no_payload() {
        for revoke in [false, true] {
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
            let rows =
                project_display_rows([("Safe project", &[WorkspaceProvider::Codex][..])]).unwrap();
            let (host_result, phone_result) = tokio::join!(
                serve(
                    Unbound::new(a),
                    host,
                    phone_pin,
                    pair,
                    hc,
                    |seen| ready(seen == pair && current.get()),
                    || {
                        current.set(!revoke);
                        ready(Ok(rows.clone()))
                    }
                ),
                fetch_on_admitted_route(Unbound::new(b), phone, host_pin, pair, cc, LIMIT)
            );
            if revoke {
                assert_eq!(host_result, Err(ReadError::Denied));
                assert_eq!(phone_result, Err(ReadError::Transport));
            } else {
                assert_eq!(host_result, Ok(()));
                assert_eq!(phone_result, Ok(rows));
            }
        }
    }

    #[tokio::test]
    async fn router_cannot_use_a_pin_for_another_phone() {
        let (host, _) = identity(Role::Host, false);
        let (phone, _) = identity(Role::Client, true);
        let (_, other_phone_pin) = identity(Role::Client, false);
        let pair = WorkspacePair {
            host: host.endpoint_id(),
            phone: phone.endpoint_id(),
        };
        let (stream, _peer) = tokio::io::duplex(64);
        let (_h, hc) = crate::cancellation();
        let result = serve(
            Unbound::new(stream),
            host,
            other_phone_pin,
            pair,
            hc,
            |_| {
                panic!("unexpected consent check");
                #[allow(unreachable_code)]
                ready(false)
            },
            || {
                panic!("unexpected project read");
                #[allow(unreachable_code)]
                ready(Ok(Vec::new()))
            },
        )
        .await;
        assert_eq!(result, Err(ReadError::Denied));
    }

    #[tokio::test]
    async fn old_catalogue_negotiation_cannot_fall_through_to_projects() {
        let (host, host_pin) = identity(Role::Host, false);
        let (phone, phone_pin) = identity(Role::Client, true);
        let pair = WorkspacePair {
            host: host.endpoint_id(),
            phone: phone.endpoint_id(),
        };
        let (a, b) = tokio::io::duplex(8192);
        let (_h, hc) = crate::cancellation();
        let (_c, cc) = crate::cancellation();
        let (host, legacy) = tokio::join!(
            serve(
                Unbound::new(a),
                host,
                phone_pin,
                pair,
                hc,
                |_| ready(true),
                || async { panic!("old catalogue cannot read workspace rows") }
            ),
            crate::tls::connect_protocol(
                Unbound::new(b),
                phone,
                host_pin,
                LIMIT,
                cc,
                b"cc-desk-catalogue-read/1"
            )
        );
        assert_eq!(host, Err(ReadError::Transport));
        assert!(legacy.is_err());
    }
}
