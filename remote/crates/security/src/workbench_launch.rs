//! Exact project/profile choices for an authenticated paired workbench launch.
use crate::catalogue_read_channel::{ReadError, bounded, receive, require_current, send};
use crate::owner_clock::Instant;
use crate::workspace_display::{ProjectDisplayAlias, WorkspaceProvider};
use crate::workspace_read_channel::WorkspacePair;
use crate::workspace_rendezvous::VerifiedWorkbenchReady;
use crate::{CancelToken, LocalIdentity, PeerPin, Role, Unbound};
use serde::{Deserialize, Serialize};
use std::{future::Future, time::Duration};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};

const ALPN: &[u8] = b"cc-desk-workbench-launch/1";
const MAX_CHOICES: usize = 96;
const MAX_CHOICES_BYTES: usize = 32 * 1024;
pub const IDLE_BUDGET: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchChoice {
    pub reference: [u8; 16],
    pub project: String,
    pub provider: WorkspaceProvider,
    pub profile: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchResult {
    WithController([u8; 16]),
    Started,
    Denied,
    Unknown,
}

fn validate(rows: &[LaunchChoice]) -> Result<(), ReadError> {
    let mut seen = std::collections::BTreeSet::new();
    if rows.len() > MAX_CHOICES
        || rows.iter().any(|row| {
            row.reference == [0; 16]
                || !seen.insert(row.reference)
                || ProjectDisplayAlias::from_explicit(&row.project).is_none()
                || ProjectDisplayAlias::from_explicit(&row.profile).is_none()
        })
    {
        return Err(ReadError::InvalidMessage);
    }
    Ok(())
}

type Binding = (Role, [u8; 32], Role, [u8; 32]);
fn pair_matches(actual: Binding, role: Role, pair: WorkspacePair) -> bool {
    actual
        == match role {
            Role::Host => (Role::Host, pair.host, Role::Client, pair.phone),
            Role::Client => (Role::Client, pair.phone, Role::Host, pair.host),
        }
}

#[allow(clippy::too_many_arguments)]
pub async fn serve<S, Auth, Choices, Launch>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    pair: WorkspacePair,
    budget: Duration,
    mut cancel: CancelToken,
    current: impl Fn() -> Auth,
    choices: impl FnOnce() -> Choices,
    launch: impl FnOnce([u8; 16], CancelToken, Instant) -> Launch,
) -> Result<Option<[u8; 16]>, ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    Auth: Future<Output = bool>,
    Choices: Future<Output = Result<Vec<LaunchChoice>, ReadError>>,
    Launch: Future<Output = LaunchResult>,
{
    if budget.is_zero() || identity.endpoint_id() != pair.host || pin.endpoint_id() != pair.phone {
        return Err(ReadError::Denied);
    }
    let end = Instant::now() + budget.min(Duration::from_secs(60));
    require_current(end, &mut cancel, current()).await?;
    let mut channel = crate::tls::accept_protocol(
        io,
        identity,
        pin,
        budget.min(crate::MAX_HANDSHAKE_BUDGET),
        cancel.clone(),
        ALPN,
    )
    .await
    .map_err(|_| ReadError::Transport)?;
    if !pair_matches(channel._context, Role::Host, pair) {
        return Err(ReadError::Denied);
    }
    require_current(end, &mut cancel, current()).await?;
    let rows = bounded(end, &mut cancel, choices()).await?;
    validate(&rows)?;
    let bytes = serde_json::to_vec(&rows).map_err(|_| ReadError::InvalidMessage)?;
    if bytes.len() > MAX_CHOICES_BYTES {
        return Err(ReadError::InvalidMessage);
    }
    require_current(end, &mut cancel, current()).await?;
    bounded(end, &mut cancel, send(&mut channel._io, &bytes)).await?;
    let raw = bounded(end, &mut cancel, receive(&mut channel._io, 16)).await?;
    let reference: [u8; 16] = raw.try_into().map_err(|_| ReadError::InvalidMessage)?;
    if !rows.iter().any(|choice| choice.reference == reference) {
        return Err(ReadError::Denied);
    }
    require_current(end, &mut cancel, current()).await?;
    let launch_cancel = cancel.clone();
    let result = bounded(end, &mut cancel, async {
        Ok(launch(reference, launch_cancel, end).await)
    })
    .await?;
    require_current(end, &mut cancel, current()).await?;
    let status: &[u8] = match result {
        LaunchResult::WithController(id) if id == reference => &[1],
        LaunchResult::WithController(_) => return Err(ReadError::Denied),
        LaunchResult::Started => &[2],
        LaunchResult::Denied => &[3],
        LaunchResult::Unknown => &[4],
    };
    bounded(end, &mut cancel, send(&mut channel._io, status)).await?;
    let receipt = bounded(end, &mut cancel, receive(&mut channel._io, 1)).await?;
    if receipt != [1] {
        return Err(ReadError::InvalidMessage);
    }
    require_current(end, &mut cancel, current()).await?;
    Ok((status == [1]).then_some(reference))
}

pub async fn invoke<S, Choice>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    tunnel: [u8; 16],
    ready: VerifiedWorkbenchReady,
    mut cancel: CancelToken,
    choose: impl FnOnce(Vec<LaunchChoice>) -> Choice,
) -> Result<LaunchResult, ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    Choice: Future<Output = Option<[u8; 16]>>,
{
    let pair = WorkspacePair {
        host: pin.endpoint_id(),
        phone: identity.endpoint_id(),
    };
    let budget = ready.admit_launch(pair, tunnel).ok_or(ReadError::Denied)?;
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
    if !pair_matches(channel._context, Role::Client, pair) {
        return Err(ReadError::Denied);
    }
    let bytes = bounded(
        end,
        &mut cancel,
        receive(&mut channel._io, MAX_CHOICES_BYTES),
    )
    .await?;
    let rows: Vec<LaunchChoice> =
        serde_json::from_slice(&bytes).map_err(|_| ReadError::InvalidMessage)?;
    validate(&rows)?;
    let references: Vec<_> = rows.iter().map(|row| row.reference).collect();
    let picked = bounded(end, &mut cancel, async {
        choose(rows).await.ok_or(ReadError::Denied)
    })
    .await?;
    if !references.contains(&picked) {
        return Err(ReadError::Denied);
    }
    // Nothing past a positively sent selection is ever retried automatically.
    let result = async {
        bounded(end, &mut cancel, send(&mut channel._io, &picked)).await?;
        let status = bounded(end, &mut cancel, receive(&mut channel._io, 1)).await?;
        let outcome = match status.as_slice() {
            [1] => LaunchResult::WithController(picked),
            [2] => LaunchResult::Started,
            [3] => LaunchResult::Denied,
            [4] => LaunchResult::Unknown,
            _ => return Err(ReadError::InvalidMessage),
        };
        bounded(end, &mut cancel, send(&mut channel._io, &[1])).await?;
        bounded(end, &mut cancel, async {
            match channel._io.read(&mut [0]).await {
                Ok(0) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(()),
                _ => Err(ReadError::Transport),
            }
        })
        .await?;
        Ok(outcome)
    }
    .await;
    result.or(Ok(LaunchResult::Unknown))
}
