//! Bounded exact transcript access for an already authenticated paired device.
use crate::catalogue_read_channel::{ReadError, bounded, receive, require_current, send};
use crate::owner_clock::Instant;
use crate::workspace_read_channel::WorkspacePair;
use crate::workspace_rendezvous::VerifiedWorkbenchReady;
use crate::{CancelToken, LocalIdentity, PeerPin, Role, Unbound};
use serde::{Deserialize, Serialize};
use std::{future::Future, time::Duration};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};

const ALPN: &[u8] = b"cc-desk-workbench-history/1";
pub const PAGE_SIZE: u32 = 32;
pub const MAX_OFFSET: u32 = 1_000_000;
const MAX_TEXT: usize = 4096;
const MAX_PAGE_BYTES: usize = 272 * 1024;
const REQUEST_BYTES: usize = 36;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryRequest {
    pub reference: [u8; 32],
    pub offset: u32,
}

impl HistoryRequest {
    fn encode(self) -> Result<[u8; REQUEST_BYTES], ReadError> {
        if self.reference == [0; 32] || self.offset > MAX_OFFSET || self.offset % PAGE_SIZE != 0 {
            return Err(ReadError::InvalidMessage);
        }
        let mut bytes = [0; REQUEST_BYTES];
        bytes[..32].copy_from_slice(&self.reference);
        bytes[32..].copy_from_slice(&self.offset.to_le_bytes());
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, ReadError> {
        if bytes.len() != REQUEST_BYTES {
            return Err(ReadError::InvalidMessage);
        }
        let request = Self {
            reference: bytes[..32]
                .try_into()
                .map_err(|_| ReadError::InvalidMessage)?,
            offset: u32::from_le_bytes(
                bytes[32..]
                    .try_into()
                    .map_err(|_| ReadError::InvalidMessage)?,
            ),
        };
        request.encode()?;
        Ok(request)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryMessage {
    pub assistant: bool,
    pub text: String,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TranscriptPage {
    pub messages: Vec<HistoryMessage>,
    pub has_more: bool,
}

impl TranscriptPage {
    fn validate(&self) -> Result<(), ReadError> {
        if self.messages.len() > PAGE_SIZE as usize
            || self.messages.iter().any(|message| {
                message.text.len() > MAX_TEXT
                    || message
                        .text
                        .chars()
                        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
            })
        {
            return Err(ReadError::InvalidMessage);
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn serve<S, A, R>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    pair: WorkspacePair,
    budget: Duration,
    mut cancel: CancelToken,
    current: impl Fn() -> A,
    read: impl FnOnce(HistoryRequest, CancelToken, Instant) -> R,
) -> Result<(), ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    A: Future<Output = bool>,
    R: Future<Output = Result<TranscriptPage, ReadError>>,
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
    if channel._context != (Role::Host, pair.host, Role::Client, pair.phone) {
        return Err(ReadError::Denied);
    }
    let bytes = bounded(end, &mut cancel, receive(&mut channel._io, REQUEST_BYTES)).await?;
    let request = HistoryRequest::decode(&bytes)?;
    require_current(end, &mut cancel, current()).await?;
    let read_cancel = cancel.clone();
    let page = bounded(end, &mut cancel, read(request, read_cancel, end)).await?;
    page.validate()?;
    let encoded = serde_json::to_vec(&page).map_err(|_| ReadError::InvalidMessage)?;
    if encoded.len() > MAX_PAGE_BYTES {
        return Err(ReadError::InvalidMessage);
    }
    require_current(end, &mut cancel, current()).await?;
    bounded(end, &mut cancel, send(&mut channel._io, &encoded)).await?;
    if bounded(end, &mut cancel, receive(&mut channel._io, 1)).await? != [1] {
        return Err(ReadError::InvalidMessage);
    }
    require_current(end, &mut cancel, current()).await?;
    bounded(end, &mut cancel, send(&mut channel._io, &[2])).await?;
    if bounded(end, &mut cancel, receive(&mut channel._io, 1)).await? != [3] {
        return Err(ReadError::InvalidMessage);
    }
    Ok(())
}

pub async fn read<S>(
    io: Unbound<S>,
    identity: LocalIdentity,
    pin: PeerPin,
    tunnel: [u8; 16],
    ready: VerifiedWorkbenchReady,
    request: HistoryRequest,
    mut cancel: CancelToken,
) -> Result<TranscriptPage, ReadError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let pair = WorkspacePair {
        host: pin.endpoint_id(),
        phone: identity.endpoint_id(),
    };
    let budget = ready.admit_history(pair, tunnel).ok_or(ReadError::Denied)?;
    let end = Instant::now() + budget;
    let encoded = request.encode()?;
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
    bounded(end, &mut cancel, send(&mut channel._io, &encoded)).await?;
    let bytes = bounded(end, &mut cancel, receive(&mut channel._io, MAX_PAGE_BYTES)).await?;
    let page: TranscriptPage =
        serde_json::from_slice(&bytes).map_err(|_| ReadError::InvalidMessage)?;
    page.validate()?;
    bounded(end, &mut cancel, send(&mut channel._io, &[1])).await?;
    if bounded(end, &mut cancel, receive(&mut channel._io, 1)).await? != [2] {
        return Err(ReadError::Denied);
    }
    bounded(end, &mut cancel, send(&mut channel._io, &[3])).await?;
    bounded(end, &mut cancel, async {
        match channel._io.read(&mut [0]).await {
            Ok(0) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(()),
            _ => Err(ReadError::Transport),
        }
    })
    .await?;
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workbench_history_requires_bounded_exact_selection_and_text() {
        let request = HistoryRequest {
            reference: [2; 32],
            offset: PAGE_SIZE,
        };
        assert_eq!(
            HistoryRequest::decode(&request.encode().unwrap()).unwrap(),
            request
        );
        assert!(
            HistoryRequest {
                reference: [0; 32],
                ..request
            }
            .encode()
            .is_err()
        );
        assert!(
            HistoryRequest {
                offset: PAGE_SIZE - 1,
                ..request
            }
            .encode()
            .is_err()
        );
        assert!(
            HistoryRequest {
                offset: MAX_OFFSET + PAGE_SIZE,
                ..request
            }
            .encode()
            .is_err()
        );
        assert!(HistoryRequest::decode(&[2; REQUEST_BYTES - 1]).is_err());
        let mut page = TranscriptPage {
            messages: vec![HistoryMessage {
                assistant: true,
                text: "hello\n\tworld".into(),
                truncated: false,
            }],
            has_more: false,
        };
        assert!(page.validate().is_ok());
        page.messages[0].text.push('\u{1b}');
        assert!(page.validate().is_err());
        page.messages[0].text = "x".repeat(MAX_TEXT + 1);
        assert!(page.validate().is_err());
    }
}
