//! Signed readiness for one project snapshot selection, separate from all other lanes.
use crate::{P256Spki, Role, owner_clock::Instant, workspace_read_channel::WorkspacePair};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use std::time::Duration;

const DOMAIN: &[u8] = b"cc-desk.workspace-ready.read-only.v1\0";
const FULL_READY_DOMAIN: &[u8] = b"cc-desk.workbench-ready.device-access.v1\0";
const FULL_MANAGEMENT_DOMAIN: &[u8] = b"cc-desk.workbench-manage-ready.device-access.v1\0";
const FULL_HISTORY_DOMAIN: &[u8] = b"cc-desk.workbench-history-ready.device-access.v1\0";
const FULL_LAUNCH_DOMAIN: &[u8] = b"cc-desk.workbench-launch-ready.device-access.v1\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkbenchIntent {
    Overview,
    Manage,
    Launch,
    History,
}

impl WorkbenchIntent {
    pub fn from_nonce(nonce: [u8; 16]) -> Self {
        match nonce[0] & 0xc0 {
            0x40 => Self::Launch,
            0x80 => Self::Manage,
            0xc0 => Self::History,
            _ => Self::Overview,
        }
    }

    pub fn bind(self, mut nonce: [u8; 16]) -> [u8; 16] {
        nonce[0] = (nonce[0] & 0x3f)
            | match self {
                Self::Overview => 0,
                Self::Launch => 0x40,
                Self::Manage => 0x80,
                Self::History => 0xc0,
            };
        nonce
    }

    fn domain(self) -> &'static [u8] {
        match self {
            Self::Overview => FULL_READY_DOMAIN,
            Self::Manage => FULL_MANAGEMENT_DOMAIN,
            Self::Launch => FULL_LAUNCH_DOMAIN,
            Self::History => FULL_HISTORY_DOMAIN,
        }
    }
}
const MAX_LIFETIME_MS: u64 = 60_000;
pub const MIN_WORKBENCH_SELECTION_MS: u64 = 26_000;

#[derive(Clone, Copy)]
pub struct WorkspaceSelection {
    pub pair: WorkspacePair,
    pub membership_binding: [u8; 32],
    pub tunnel: [u8; 16],
    pub offer: [u8; 16],
    pub offer_digest: [u8; 32],
    pub nonce: [u8; 16],
}

impl WorkspaceSelection {
    pub fn signing_bytes(self, expires_ms: u64) -> Vec<u8> {
        self.transcript(DOMAIN, expires_ms)
    }

    pub fn full_access_signing_bytes(self, expires_ms: u64) -> Vec<u8> {
        self.transcript(WorkbenchIntent::from_nonce(self.nonce).domain(), expires_ms)
    }

    fn transcript(self, domain: &[u8], expires_ms: u64) -> Vec<u8> {
        [
            domain,
            &self.pair.host,
            &self.pair.phone,
            &self.membership_binding,
            &self.tunnel,
            &self.offer,
            &self.offer_digest,
            &self.nonce,
            &expires_ms.to_be_bytes(),
        ]
        .concat()
    }
}

pub fn readiness_envelope(expires_ms: u64, signature: [u8; 64]) -> String {
    URL_SAFE_NO_PAD.encode([&expires_ms.to_be_bytes()[..], &signature[..]].concat())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidWorkspaceReadiness;

pub struct VerifiedWorkspaceReady {
    selection: WorkspaceSelection,
    end: Instant,
}

impl VerifiedWorkspaceReady {
    pub(crate) fn admit(self, pair: WorkspacePair, tunnel: [u8; 16]) -> Option<Duration> {
        if self.selection.pair != pair || self.selection.tunnel != tunnel {
            return None;
        }
        let remaining = self.end.saturating_duration_since(Instant::now());
        (!remaining.is_zero()).then_some(remaining)
    }
}

/// The host key and expected fields are obtained from the current local pairing
/// and selected project-only offer, never from a relay response.
fn verify_readiness(
    host: &P256Spki,
    expected: WorkspaceSelection,
    envelope: &str,
    now_ms: u64,
    offer_expires_ms: u64,
    ready_domain: &[u8],
) -> Result<VerifiedWorkspaceReady, InvalidWorkspaceReadiness> {
    let checked_at = Instant::now();
    if expected.pair.host != host.endpoint_id(Role::Host)
        || expected.pair.phone == [0; 32]
        || expected.membership_binding == [0; 32]
        || expected.tunnel == [0; 16]
        || expected.offer == [0; 16]
        || expected.offer_digest == [0; 32]
        || expected.nonce == [0; 16]
        || envelope.len() != 96
    {
        return Err(InvalidWorkspaceReadiness);
    }
    let wire = URL_SAFE_NO_PAD
        .decode(envelope)
        .map_err(|_| InvalidWorkspaceReadiness)?;
    let (expiry, signature) = wire.split_at_checked(8).ok_or(InvalidWorkspaceReadiness)?;
    let expiry = u64::from_be_bytes(expiry.try_into().map_err(|_| InvalidWorkspaceReadiness)?);
    let remaining = expiry
        .checked_sub(now_ms)
        .filter(|remaining| (1..=MAX_LIFETIME_MS).contains(remaining) && expiry <= offer_expires_ms)
        .ok_or(InvalidWorkspaceReadiness)?;
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &host.0[26..])
        .verify(&expected.transcript(ready_domain, expiry), signature)
        .map_err(|_| InvalidWorkspaceReadiness)?;
    Ok(VerifiedWorkspaceReady {
        selection: expected,
        end: checked_at + Duration::from_millis(remaining),
    })
}

const OFFER_DOMAIN: &[u8] = b"cc-desk.workspace-offer.read-only.v1\0";
const FULL_OFFER_DOMAIN: &[u8] = b"cc-desk.workbench-offer.device-access.v1\0";

#[derive(Clone, Copy)]
pub struct WorkspaceOffer {
    pub pair: WorkspacePair,
    pub membership_binding: [u8; 32],
    pub tunnel: [u8; 16],
    pub offer: [u8; 16],
}

impl WorkspaceOffer {
    pub fn signing_bytes(self, expires_ms: u64) -> Vec<u8> {
        self.transcript(OFFER_DOMAIN, expires_ms)
    }

    pub fn full_access_signing_bytes(self, expires_ms: u64) -> Vec<u8> {
        self.transcript(FULL_OFFER_DOMAIN, expires_ms)
    }

    fn transcript(self, domain: &[u8], expires_ms: u64) -> Vec<u8> {
        [
            domain,
            &self.pair.host,
            &self.pair.phone,
            &self.membership_binding,
            &self.tunnel,
            &self.offer,
            &expires_ms.to_be_bytes(),
        ]
        .concat()
    }

    pub fn envelope(self, expires_ms: u64, signature: [u8; 64]) -> String {
        URL_SAFE_NO_PAD.encode(
            [
                &self.offer[..],
                &expires_ms.to_be_bytes()[..],
                &signature[..],
            ]
            .concat(),
        )
    }

    pub fn select(self, offer_digest: [u8; 32], nonce: [u8; 16]) -> WorkspaceSelection {
        WorkspaceSelection {
            pair: self.pair,
            membership_binding: self.membership_binding,
            tunnel: self.tunnel,
            offer: self.offer,
            offer_digest,
            nonce,
        }
    }
}

pub struct VerifiedWorkspaceOffer {
    offer: WorkspaceOffer,
    host: P256Spki,
    digest: [u8; 32],
    expiry_ms: u64,
    end: Instant,
}

impl VerifiedWorkspaceOffer {
    pub fn offer_id(&self) -> [u8; 16] {
        self.offer.offer
    }

    pub fn verify_selection(
        &self,
        nonce: [u8; 16],
        envelope: &str,
        now_ms: u64,
    ) -> Result<VerifiedWorkspaceReady, InvalidWorkspaceReadiness> {
        self.verify_ready(nonce, envelope, now_ms, DOMAIN)
    }

    fn verify_ready(
        &self,
        nonce: [u8; 16],
        envelope: &str,
        now_ms: u64,
        domain: &[u8],
    ) -> Result<VerifiedWorkspaceReady, InvalidWorkspaceReadiness> {
        if Instant::now() >= self.end {
            return Err(InvalidWorkspaceReadiness);
        }
        let mut ready = verify_readiness(
            &self.host,
            self.offer.select(self.digest, nonce),
            envelope,
            now_ms,
            self.expiry_ms,
            domain,
        )?;
        ready.end = ready.end.min(self.end);
        Ok(ready)
    }
}

pub fn verify_offer(
    host: &P256Spki,
    phone: [u8; 32],
    membership_binding: [u8; 32],
    tunnel: [u8; 16],
    advertised_digest: [u8; 32],
    envelope: &str,
    now_ms: u64,
) -> Result<VerifiedWorkspaceOffer, InvalidWorkspaceReadiness> {
    checked_offer(
        host,
        phone,
        membership_binding,
        tunnel,
        advertised_digest,
        envelope,
        now_ms,
        OFFER_DOMAIN,
    )
}

/// Signature proof for the full-device lane; cannot be passed to the
/// one-shot project client. Still requires actual host-side authorization.
pub struct VerifiedWorkbenchOffer(VerifiedWorkspaceOffer);

pub struct VerifiedWorkbenchReady(VerifiedWorkspaceReady);

impl VerifiedWorkbenchOffer {
    pub fn offer_id(&self) -> [u8; 16] {
        self.0.offer_id()
    }

    pub fn expires_unix_ms(&self) -> u64 {
        self.0.expiry_ms
    }

    pub fn verify_selection(
        &self,
        nonce: [u8; 16],
        envelope: &str,
        now_ms: u64,
    ) -> Result<VerifiedWorkbenchReady, InvalidWorkspaceReadiness> {
        self.0
            .verify_ready(
                nonce,
                envelope,
                now_ms,
                WorkbenchIntent::from_nonce(nonce).domain(),
            )
            .map(VerifiedWorkbenchReady)
    }
}

impl VerifiedWorkbenchReady {
    pub(crate) fn admit(self, pair: WorkspacePair, tunnel: [u8; 16]) -> Option<Duration> {
        if WorkbenchIntent::from_nonce(self.0.selection.nonce) != WorkbenchIntent::Overview {
            return None;
        }
        self.0.admit(pair, tunnel)
    }

    pub(crate) fn admit_launch(self, pair: WorkspacePair, tunnel: [u8; 16]) -> Option<Duration> {
        if WorkbenchIntent::from_nonce(self.0.selection.nonce) != WorkbenchIntent::Launch {
            return None;
        }
        self.0.admit(pair, tunnel)
    }

    pub(crate) fn admit_history(self, pair: WorkspacePair, tunnel: [u8; 16]) -> Option<Duration> {
        if WorkbenchIntent::from_nonce(self.0.selection.nonce) != WorkbenchIntent::History {
            return None;
        }
        self.0.admit(pair, tunnel)
    }

    pub(crate) fn into_management_selection(
        self,
        tunnel: [u8; 16],
    ) -> Option<(WorkspaceSelection, Instant)> {
        (self.0.selection.tunnel == tunnel
            && WorkbenchIntent::from_nonce(self.0.selection.nonce) == WorkbenchIntent::Manage
            && Instant::now() < self.0.end)
            .then_some((self.0.selection, self.0.end))
    }
}

pub fn verify_workbench_offer(
    host: &P256Spki,
    phone: [u8; 32],
    membership_binding: [u8; 32],
    tunnel: [u8; 16],
    advertised_digest: [u8; 32],
    envelope: &str,
    now_ms: u64,
) -> Result<VerifiedWorkbenchOffer, InvalidWorkspaceReadiness> {
    checked_offer(
        host,
        phone,
        membership_binding,
        tunnel,
        advertised_digest,
        envelope,
        now_ms,
        FULL_OFFER_DOMAIN,
    )
    .map(VerifiedWorkbenchOffer)
}

#[allow(clippy::too_many_arguments)]
fn checked_offer(
    host: &P256Spki,
    phone: [u8; 32],
    membership_binding: [u8; 32],
    tunnel: [u8; 16],
    advertised_digest: [u8; 32],
    envelope: &str,
    now_ms: u64,
    domain: &[u8],
) -> Result<VerifiedWorkspaceOffer, InvalidWorkspaceReadiness> {
    let checked_at = Instant::now();
    if phone == [0; 32]
        || membership_binding == [0; 32]
        || tunnel == [0; 16]
        || advertised_digest == [0; 32]
        || envelope.len() != 118
        || ring::digest::digest(&ring::digest::SHA256, envelope.as_bytes()).as_ref()
            != advertised_digest
    {
        return Err(InvalidWorkspaceReadiness);
    }
    let wire = URL_SAFE_NO_PAD
        .decode(envelope)
        .map_err(|_| InvalidWorkspaceReadiness)?;
    if wire.len() != 88 {
        return Err(InvalidWorkspaceReadiness);
    }
    let offer = WorkspaceOffer {
        pair: WorkspacePair {
            host: host.endpoint_id(Role::Host),
            phone,
        },
        membership_binding,
        tunnel,
        offer: wire[..16]
            .try_into()
            .map_err(|_| InvalidWorkspaceReadiness)?,
    };
    if offer.offer == [0; 16] {
        return Err(InvalidWorkspaceReadiness);
    }
    let expiry_ms = u64::from_be_bytes(
        wire[16..24]
            .try_into()
            .map_err(|_| InvalidWorkspaceReadiness)?,
    );
    let remaining = expiry_ms
        .checked_sub(now_ms)
        .filter(|ms| (1..=MAX_LIFETIME_MS).contains(ms))
        .ok_or(InvalidWorkspaceReadiness)?;
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &host.0[26..])
        .verify(&offer.transcript(domain, expiry_ms), &wire[24..])
        .map_err(|_| InvalidWorkspaceReadiness)?;
    Ok(VerifiedWorkspaceOffer {
        offer,
        host: host.clone(),
        digest: advertised_digest,
        expiry_ms,
        end: checked_at + Duration::from_millis(remaining),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
    };

    #[test]
    fn readiness_is_bound_to_the_exact_phone_offer_nonce_and_tunnel() {
        let entropy = SystemRandom::new();
        let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &entropy).unwrap();
        let pair =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, key.as_ref(), &entropy)
                .unwrap();
        let (_, fixture) = crate::test_identities::identity(false, false);
        let mut spki = fixture[..26].to_vec();
        spki.extend_from_slice(pair.public_key().as_ref());
        let host = P256Spki::new(&spki).unwrap();
        let selection = WorkspaceSelection {
            pair: WorkspacePair {
                host: host.endpoint_id(Role::Host),
                phone: [1; 32],
            },
            membership_binding: [2; 32],
            tunnel: [3; 16],
            offer: [4; 16],
            offer_digest: [5; 32],
            nonce: [6; 16],
        };
        let signature = pair.sign(&entropy, &selection.signing_bytes(3000)).unwrap();
        let wire = readiness_envelope(3000, signature.as_ref().try_into().unwrap());
        let verified = verify_readiness(&host, selection, &wire, 1000, 4000, DOMAIN).unwrap();
        assert!(verified.admit(selection.pair, selection.tunnel).is_some());
        let mut wrong_pair = selection.pair;
        wrong_pair.phone[0] ^= 1;
        for different in [
            WorkspaceSelection {
                pair: wrong_pair,
                ..selection
            },
            WorkspaceSelection {
                tunnel: [7; 16],
                ..selection
            },
            WorkspaceSelection {
                offer_digest: [7; 32],
                ..selection
            },
            WorkspaceSelection {
                nonce: [7; 16],
                ..selection
            },
            WorkspaceSelection {
                membership_binding: [7; 32],
                ..selection
            },
        ] {
            assert!(verify_readiness(&host, different, &wire, 1000, 4000, DOMAIN).is_err());
        }
        assert!(verify_readiness(&host, selection, &wire, 3000, 4000, DOMAIN).is_err());
        assert!(verify_readiness(&host, selection, &wire, 1000, 2999, DOMAIN).is_err());
    }

    #[test]
    fn selects_only_a_project_offer_for_the_exact_pair() {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
            .unwrap();
        let (_, fixture) = crate::test_identities::identity(false, false);
        let mut spki = fixture[..26].to_vec();
        spki.extend_from_slice(key.public_key().as_ref());
        let host = P256Spki::new(&spki).unwrap();
        let pair = WorkspacePair {
            host: host.endpoint_id(Role::Host),
            phone: [1; 32],
        };
        let offer = WorkspaceOffer {
            pair,
            membership_binding: [2; 32],
            tunnel: [3; 16],
            offer: [4; 16],
        };
        let sign = |bytes: &[u8]| -> [u8; 64] {
            key.sign(&rng, bytes).unwrap().as_ref().try_into().unwrap()
        };
        let signed_offer = offer.envelope(4000, sign(&offer.signing_bytes(4000)));
        let digest = ring::digest::digest(&ring::digest::SHA256, signed_offer.as_bytes())
            .as_ref()
            .try_into()
            .unwrap();
        let verified = verify_offer(
            &host,
            pair.phone,
            offer.membership_binding,
            offer.tunnel,
            digest,
            &signed_offer,
            1000,
        )
        .unwrap();
        let nonce = [6; 16];
        let selected = offer.select(digest, nonce);
        let ready = readiness_envelope(3000, sign(&selected.signing_bytes(3000)));
        assert!(verified.verify_selection(nonce, &ready, 1000).is_ok());
        assert!(verified.verify_selection([7; 16], &ready, 1000).is_err());
        assert!(
            verify_offer(
                &host,
                [7; 32],
                offer.membership_binding,
                offer.tunnel,
                digest,
                &signed_offer,
                1000
            )
            .is_err()
        );
        let management = crate::session_management_channel::ManagementOffer {
            tunnel: offer.tunnel,
            membership_binding: offer.membership_binding,
            offer: offer.offer,
            host: pair.host,
            phone: pair.phone,
        };
        let wrong = management.envelope(4000, sign(&management.signing_bytes(4000)));
        let wrong_digest = ring::digest::digest(&ring::digest::SHA256, wrong.as_bytes())
            .as_ref()
            .try_into()
            .unwrap();
        assert!(
            verify_offer(
                &host,
                pair.phone,
                offer.membership_binding,
                offer.tunnel,
                wrong_digest,
                &wrong,
                1000
            )
            .is_err()
        );
    }

    #[test]
    fn workbench_proofs_cannot_be_used_as_one_shot_project_proofs() {
        let entropy = SystemRandom::new();
        let pkcs8 =
            EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &entropy).unwrap();
        let key =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &entropy)
                .unwrap();
        let (_, fixture) = crate::test_identities::identity(false, false);
        let mut spki = fixture[..26].to_vec();
        spki.extend_from_slice(key.public_key().as_ref());
        let host = P256Spki::new(&spki).unwrap();
        let offer = WorkspaceOffer {
            pair: WorkspacePair {
                host: host.endpoint_id(Role::Host),
                phone: [1; 32],
            },
            membership_binding: [2; 32],
            tunnel: [3; 16],
            offer: [4; 16],
        };
        for full in [false, true] {
            let bytes = if full {
                offer.full_access_signing_bytes(4000)
            } else {
                offer.signing_bytes(4000)
            };
            let signature = key.sign(&entropy, &bytes).unwrap();
            let wire = offer.envelope(4000, signature.as_ref().try_into().unwrap());
            let digest: [u8; 32] = ring::digest::digest(&ring::digest::SHA256, wire.as_bytes())
                .as_ref()
                .try_into()
                .unwrap();
            let project = verify_offer(
                &host,
                offer.pair.phone,
                offer.membership_binding,
                offer.tunnel,
                digest,
                &wire,
                1000,
            );
            let workbench = verify_workbench_offer(
                &host,
                offer.pair.phone,
                offer.membership_binding,
                offer.tunnel,
                digest,
                &wire,
                1000,
            );
            assert_eq!(project.is_ok(), !full);
            assert_eq!(workbench.is_ok(), full);
            if let Ok(workbench) = workbench {
                let nonce = [5; 16];
                let exact = offer.select(digest, nonce);
                let sign_ready = |bytes: Vec<u8>| {
                    let sig = key.sign(&entropy, &bytes).unwrap();
                    readiness_envelope(3000, sig.as_ref().try_into().unwrap())
                };
                let project_only = sign_ready(exact.signing_bytes(3000));
                assert!(
                    workbench
                        .verify_selection(nonce, &project_only, 1000)
                        .is_err()
                );
                use crate::session_management_channel::VerifiedManagementRoute;
                let full = sign_ready(exact.full_access_signing_bytes(3000));
                assert!(
                    VerifiedManagementRoute::from_workbench(
                        workbench.verify_selection(nonce, &full, 1000).unwrap(),
                        offer.tunnel
                    )
                    .is_err()
                );
                let manage_nonce = WorkbenchIntent::Manage.bind(nonce);
                let manage = offer.select(digest, manage_nonce);
                let manage_wire = sign_ready(manage.full_access_signing_bytes(3000));
                assert!(
                    workbench
                        .verify_selection(nonce, &manage_wire, 1000)
                        .is_err()
                );
                assert!(
                    workbench
                        .verify_selection(manage_nonce, &full, 1000)
                        .is_err()
                );
                assert!(
                    workbench
                        .verify_selection(manage_nonce, &manage_wire, 1000)
                        .unwrap()
                        .admit(offer.pair, offer.tunnel)
                        .is_none()
                );
                assert!(
                    VerifiedManagementRoute::from_workbench(
                        workbench
                            .verify_selection(manage_nonce, &manage_wire, 1000)
                            .unwrap(),
                        offer.tunnel
                    )
                    .is_ok()
                );
                assert!(workbench.verify_selection([6; 16], &full, 1000).is_err());
                assert!(
                    workbench
                        .verify_selection(nonce, &full, 1000)
                        .unwrap()
                        .admit(offer.pair, [7; 16])
                        .is_none()
                );
                assert!(
                    workbench
                        .verify_selection(nonce, &full, 1000)
                        .unwrap()
                        .admit(offer.pair, offer.tunnel)
                        .is_some()
                );
            }
        }
    }
}
