//! Candidate control DTOs only. Authentication, delivery, durable facts and
//! settlement are checked by the native Host, never established by this codec.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    HostWritten,
    Rejected,
    Partial,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Known,
    Missing,
    TooOld,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Disposition {
    Advanced,
    AlreadySettled,
    Rejected,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PendingInput {
    pub operation: String,
    pub sequence: String,
    pub outcome: Outcome,
    #[serde(deserialize_with = "required_nullable")]
    pub proof: Option<String>,
}

pub const MAX_DIALOGUE_LINES: usize = 32;
pub const MAX_DIALOGUE_TEXT: usize = 200;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueLine {
    pub assistant: bool,
    pub text: String,
    pub truncated: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "message", deny_unknown_fields, rename_all_fields = "camelCase")]
pub enum Message {
    DialogueRead {
        profile: u16,
        request: String,
        offset: u32,
    },
    DialoguePage {
        profile: u16,
        request: String,
        offset: u32,
        #[serde(deserialize_with = "required_nullable")]
        lines: Option<Vec<DialogueLine>>,
        has_more: bool,
    },
    LeaseState {
        profile: u16,
        request: String,
    },
    LeaseStateReply {
        profile: u16,
        request: String,
        lease: String,
        fence: String,
        not_after_host_ms: String,
        next_renewal_sequence: String,
    },
    LeaseRenew {
        profile: u16,
        request: String,
        lease: String,
        fence: String,
        renewal_sequence: String,
    },
    LeaseRenewed {
        profile: u16,
        request: String,
        lease: String,
        fence: String,
        renewal_sequence: String,
        not_after_host_ms: String,
    },
    InputCursor {
        profile: u16,
        request: String,
    },
    InputCursorState {
        profile: u16,
        request: String,
        #[serde(deserialize_with = "required_nullable")]
        next_sequence: Option<String>,
        #[serde(deserialize_with = "required_nullable")]
        pending: Option<PendingInput>,
    },
    WindowGranted {
        profile: u16,
        request: String,
        window: String,
        not_after_host_ms: String,
    },
    ProjectionAcknowledged {
        profile: u16,
        stamp: crate::projection::Stamp,
    },
    InputReceipt {
        profile: u16,
        operation: String,
        sequence: String,
        outcome: Outcome,
        #[serde(deserialize_with = "required_nullable")]
        proof: Option<String>,
    },
    InputNotAccepted {
        profile: u16,
        operation: String,
        sequence: String,
    },
    ReceiptQuery {
        profile: u16,
        request: String,
        operation: String,
        sequence: String,
    },
    ReceiptStatus {
        profile: u16,
        request: String,
        operation: String,
        sequence: String,
        status: Status,
        #[serde(deserialize_with = "required_nullable")]
        outcome: Option<Outcome>,
        #[serde(deserialize_with = "required_nullable")]
        proof: Option<String>,
    },
    ReceiptAck {
        profile: u16,
        request: String,
        operation: String,
        sequence: String,
        outcome: Outcome,
        proof: String,
    },
    ReceiptSettled {
        profile: u16,
        request: String,
        operation: String,
        sequence: String,
        outcome: Outcome,
        disposition: Disposition,
    },
}
impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ControlIo(<untrusted-sensitive-metadata>)")
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error;
fn required_nullable<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d)
}
fn counter(s: &str) -> bool {
    s.parse::<u64>().is_ok_and(|n| n != 0 && n.to_string() == s)
}
fn hex(s: &str, bytes: usize) -> bool {
    s.len() == bytes * 2
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && s.bytes().any(|b| b != b'0')
}
fn final_outcome(o: Outcome) -> bool {
    matches!(o, Outcome::HostWritten | Outcome::Rejected)
}
fn receipt(o: Outcome, proof: &Option<String>) -> bool {
    match proof {
        Some(p) => final_outcome(o) && hex(p, 32),
        None => !final_outcome(o),
    }
}
fn identity(operation: &str, sequence: &str) -> bool {
    hex(operation, 16) && counter(sequence)
}
impl Message {
    fn valid(&self) -> bool {
        match self {
            Self::DialogueRead {
                profile,
                request,
                offset,
            } => *profile == 1 && counter(request) && *offset <= 100_000 && *offset % 32 == 0,
            Self::DialoguePage {
                profile,
                request,
                offset,
                lines,
                has_more,
            } => {
                *profile == 1
                    && counter(request)
                    && *offset <= 100_000
                    && *offset % 32 == 0
                    && match lines {
                        None => !has_more,
                        Some(lines) => {
                            lines.len() <= MAX_DIALOGUE_LINES
                                && lines.iter().all(|line| {
                                    line.text.len() <= MAX_DIALOGUE_TEXT
                                        && !line
                                            .text
                                            .chars()
                                            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
                                })
                        }
                    }
            }
            Self::LeaseState { profile, request } => *profile == 1 && counter(request),
            Self::LeaseStateReply {
                profile,
                request,
                lease,
                fence,
                not_after_host_ms,
                next_renewal_sequence,
            } => {
                *profile == 1
                    && counter(request)
                    && hex(lease, 16)
                    && counter(fence)
                    && counter(not_after_host_ms)
                    && counter(next_renewal_sequence)
            }
            Self::LeaseRenew {
                profile,
                request,
                lease,
                fence,
                renewal_sequence,
            } => {
                *profile == 1
                    && counter(request)
                    && hex(lease, 16)
                    && counter(fence)
                    && counter(renewal_sequence)
            }
            Self::LeaseRenewed {
                profile,
                request,
                lease,
                fence,
                renewal_sequence,
                not_after_host_ms,
            } => {
                *profile == 1
                    && counter(request)
                    && hex(lease, 16)
                    && counter(fence)
                    && counter(renewal_sequence)
                    && counter(not_after_host_ms)
            }
            Self::InputCursor { profile, request } => *profile == 1 && counter(request),
            Self::InputCursorState {
                profile,
                request,
                next_sequence,
                pending,
            } => {
                *profile == 1
                    && counter(request)
                    && match (next_sequence, pending) {
                        (Some(next), None) => counter(next),
                        (None, Some(p)) => {
                            identity(&p.operation, &p.sequence) && receipt(p.outcome, &p.proof)
                        }
                        _ => false,
                    }
            }
            Self::WindowGranted {
                profile,
                request,
                window,
                not_after_host_ms,
            } => *profile == 1 && counter(request) && hex(window, 32) && counter(not_after_host_ms),
            Self::ProjectionAcknowledged { profile, stamp } => {
                *profile == 1
                    && crate::projection::encode_ack(
                        &crate::projection::Ack {
                            profile: 1,
                            stamp: stamp.clone(),
                        },
                        1,
                    )
                    .is_ok()
            }
            Self::InputReceipt {
                profile,
                operation,
                sequence,
                outcome,
                proof,
            } => *profile == 1 && identity(operation, sequence) && receipt(*outcome, proof),
            Self::InputNotAccepted {
                profile,
                operation,
                sequence,
            } => *profile == 1 && identity(operation, sequence),
            Self::ReceiptQuery {
                profile,
                request,
                operation,
                sequence,
            } => *profile == 1 && counter(request) && identity(operation, sequence),
            Self::ReceiptStatus {
                profile,
                request,
                operation,
                sequence,
                status,
                outcome,
                proof,
            } => {
                *profile == 1
                    && counter(request)
                    && identity(operation, sequence)
                    && match (status, outcome) {
                        (Status::Known, Some(o)) => receipt(*o, proof),
                        (Status::Missing | Status::TooOld, None) => proof.is_none(),
                        _ => false,
                    }
            }
            Self::ReceiptAck {
                profile,
                request,
                operation,
                sequence,
                outcome,
                proof,
            } => {
                *profile == 1
                    && counter(request)
                    && identity(operation, sequence)
                    && final_outcome(*outcome)
                    && hex(proof, 32)
            }
            Self::ReceiptSettled {
                profile,
                request,
                operation,
                sequence,
                outcome,
                ..
            } => {
                *profile == 1
                    && counter(request)
                    && identity(operation, sequence)
                    && final_outcome(*outcome)
            }
        }
    }
}
fn bounded_json(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > crate::input::MAX_PAYLOAD {
        return false;
    }
    let (mut depth, mut quoted, mut escaped) = (0u8, false, false);
    for &b in bytes {
        if quoted {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                quoted = false;
            }
        } else {
            match b {
                b'"' => quoted = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > 16 {
                        return false;
                    }
                }
                b'}' | b']' => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
    }
    depth == 0 && !quoted
}
pub fn encode(message: &Message) -> Result<Vec<u8>, Error> {
    if !message.valid() {
        return Err(Error);
    }
    let bytes = serde_json::to_vec(message).map_err(|_| Error)?;
    if !bounded_json(&bytes) {
        return Err(Error);
    }
    Ok(bytes)
}
pub fn decode(bytes: &[u8]) -> Result<Message, Error> {
    if !bounded_json(bytes) {
        return Err(Error);
    }
    let value: Message = serde_json::from_slice(bytes).map_err(|_| Error)?;
    if !value.valid() {
        return Err(Error);
    }
    // Serde also accepts externally-tagged map forms for unit enums. The phone
    // schema requires scalar strings and explicit nullable fields, not aliases.
    let raw: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Error)?;
    if raw != serde_json::to_value(&value).map_err(|_| Error)? {
        return Err(Error);
    }
    Ok(value)
}

#[cfg(test)]
mod dialogue_tests {
    use super::*;

    #[test]
    fn exact_dialogue_page_is_typed_bounded_and_distinct_from_input() {
        let request = Message::DialogueRead {
            profile: 1,
            request: "9".into(),
            offset: 32,
        };
        assert_eq!(decode(&encode(&request).unwrap()).unwrap(), request);
        let result = Message::DialoguePage {
            profile: 1,
            request: "9".into(),
            offset: 32,
            lines: Some(vec![DialogueLine {
                assistant: true,
                text: "你好".into(),
                truncated: false,
            }]),
            has_more: false,
        };
        assert_eq!(decode(&encode(&result).unwrap()).unwrap(), result);
        assert!(
            decode(br#"{"message":"DialogueRead","profile":1,"request":"9","offset":1}"#).is_err()
        );
        assert!(decode(br#"{"message":"DialogueRead","profile":1,"request":"9","offset":0,"session":"not-a-selector"}"#).is_err());
        assert!(decode(br#"{"message":"DialoguePage","profile":1,"request":"9","offset":0,"lines":null,"hasMore":true}"#).is_err());
        assert!(decode(br#"{"message":"DialoguePage","profile":1,"request":"9","offset":0,"lines":[{"assistant":true,"text":"text","truncated":false,"approval":"allowed"}],"hasMore":false}"#).is_err());
    }
}
