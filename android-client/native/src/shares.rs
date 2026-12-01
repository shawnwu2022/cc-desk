//! Signed, bounded live offers from the originally verified desktop.
//! A catalog is a display/selection token only. It cannot start a session.
use crate::enrollment::{
    InvalidEnrollment, RestoredMembership, lower_hex, nonzero_decimal, read_envelope,
    signed_message, verify_signature,
};
use cc_desk_remote_record::{
    appbind::CanonicalOrigin,
    grant::{DataRole, SessionScope, encode_scope},
};
use cc_desk_remote_security::{
    CancelToken, LocalIdentity, P256Spki, PeerPin, Role, Unbound,
    catalogue_read_channel::{CataloguePair, ReadError, fetch_admitted},
    catalogue_rendezvous::{VerifiedCatalogueOffer, VerifiedCatalogueReady},
    session_catalogue::{DisplayRow, ListMode},
};
use ring::digest;
use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncWrite};

const CATALOG_DOMAIN: &[u8] = b"cc-desk.native-pairing.shares.v1\0";
const MAX_OFFERS: usize = 4;
const MAX_CATALOG_TTL_MS: u64 = 60_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OfferDto {
    #[serde(default = "observer", deserialize_with = "role")]
    role: DataRole,
    offer_id: String,
    session: String,
    run: String,
    generation: String,
    label: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CatalogDto {
    version: u8,
    relay_origin: CanonicalOrigin,
    tunnel: String,
    endpoint_binding: String,
    catalog_id: String,
    offers: Vec<OfferDto>,
    expires_unix_ms: String,
}

pub struct VerifiedCatalog {
    route: CanonicalOrigin,
    tunnel: [u8; 16],
    endpoint_binding: [u8; 32],
    id: [u8; 16],
    digest: [u8; 32],
    expires_unix_ms: u64,
    offers: Vec<VerifiedOffer>,
}

pub struct VerifiedOffer {
    role: DataRole,
    id: [u8; 16],
    scope: SessionScope,
    label: String,
}

/// This route can only read a catalogue over its separate ALPN. Its proof
/// is deliberately not convertible into the single-session Viewer authority.
pub fn verify_catalogue_route_offer(
    member: &RestoredMembership,
    signed: &str,
    relay_digest: [u8; 32],
    now_unix_ms: u64,
) -> Result<cc_desk_remote_security::catalogue_rendezvous::VerifiedCatalogueOffer, InvalidEnrollment>
{
    verify_catalogue_route_offer_for(
        member,
        signed,
        relay_digest,
        now_unix_ms,
        ListMode::Sessions,
    )
}

pub fn verify_catalogue_route_offer_for(
    member: &RestoredMembership,
    signed: &str,
    relay_digest: [u8; 32],
    now_unix_ms: u64,
    mode: ListMode,
) -> Result<VerifiedCatalogueOffer, InvalidEnrollment> {
    let host = cc_desk_remote_security::P256Spki::new(member.host_spki())
        .map_err(|_| InvalidEnrollment)?;
    cc_desk_remote_security::catalogue_rendezvous::verify_offer_for(
        &host,
        member.tunnel(),
        member.endpoint_binding(),
        relay_digest,
        signed,
        now_unix_ms,
        mode,
    )
    .map_err(|_| InvalidEnrollment)
}

/// A consumed, exact device selection for one read. This does not grant a
/// session, revive a terminal lease, or admit a new relay connection.
pub struct SelectedCatalogueRead {
    pin: PeerPin,
    pair: CataloguePair,
    ready: VerifiedCatalogueReady,
    mode: ListMode,
}

pub fn prepare_catalogue_read(
    member: &RestoredMembership,
    offer: &VerifiedCatalogueOffer,
    nonce: [u8; 16],
    signed_ready: &str,
    now_unix_ms: u64,
) -> Result<SelectedCatalogueRead, InvalidEnrollment> {
    let ready = offer
        .verify_selection(nonce, signed_ready, now_unix_ms)
        .map_err(|_| InvalidEnrollment)?;
    let selection = ready.selection();
    if selection.tunnel != member.tunnel()
        || selection.endpoint_binding != member.endpoint_binding()
    {
        return Err(InvalidEnrollment);
    }
    let host = P256Spki::new(member.host_spki()).map_err(|_| InvalidEnrollment)?;
    Ok(SelectedCatalogueRead {
        pin: PeerPin::new(Role::Host, host),
        pair: CataloguePair {
            host: member.host_id(),
            client: member.catalogue_client_id()?,
        },
        ready,
        mode: offer.mode(),
    })
}

impl SelectedCatalogueRead {
    /// The native route owner supplies the stream and its admitted tunnel ID.
    /// The local key must be the endpoint key from the restored membership.
    pub async fn fetch<S>(
        self,
        io: Unbound<S>,
        identity: LocalIdentity,
        route_tunnel: [u8; 16],
        now_unix_ms: u64,
        cancel: CancelToken,
        mode: ListMode,
    ) -> Result<Vec<DisplayRow>, ReadError>
    where
        S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    {
        if mode != self.mode
            || identity.role() != Role::Client
            || identity.endpoint_id() != self.pair.client
        {
            return Err(ReadError::Denied);
        }
        fetch_admitted(
            io,
            identity,
            self.pin,
            self.pair,
            route_tunnel,
            self.ready,
            now_unix_ms,
            cancel,
            mode,
        )
        .await
    }
}

/// A project invitation can only be restored for the exact local membership.
/// Being able to read sessions does not produce an instance of this type.
pub struct PairedWorkspaceOffer {
    proof: cc_desk_remote_security::workspace_rendezvous::VerifiedWorkspaceOffer,
    host: [u8; 32],
    phone: [u8; 32],
    binding: [u8; 32],
    tunnel: [u8; 16],
}

pub fn verify_workspace_route_offer(
    member: &RestoredMembership,
    signed: &str,
    relay_digest: [u8; 32],
    now_unix_ms: u64,
) -> Result<PairedWorkspaceOffer, InvalidEnrollment> {
    let host = P256Spki::new(member.host_spki()).map_err(|_| InvalidEnrollment)?;
    let phone = member.catalogue_client_id()?;
    let tunnel = member.tunnel();
    let binding = member.endpoint_binding();
    let proof = cc_desk_remote_security::workspace_rendezvous::verify_offer(
        &host,
        phone,
        binding,
        tunnel,
        relay_digest,
        signed,
        now_unix_ms,
    )
    .map_err(|_| InvalidEnrollment)?;
    Ok(PairedWorkspaceOffer {
        proof,
        host: member.host_id(),
        phone,
        binding,
        tunnel,
    })
}

impl PairedWorkspaceOffer {
    pub fn offer_id(&self) -> [u8; 16] {
        self.proof.offer_id()
    }

    pub fn select(
        self,
        member: &RestoredMembership,
        nonce: [u8; 16],
        signed_ready: &str,
        now_unix_ms: u64,
    ) -> Result<SelectedWorkspaceRead, InvalidEnrollment> {
        if self.host != member.host_id()
            || self.phone != member.catalogue_client_id()?
            || self.binding != member.endpoint_binding()
            || self.tunnel != member.tunnel()
        {
            return Err(InvalidEnrollment);
        }
        let ready = self
            .proof
            .verify_selection(nonce, signed_ready, now_unix_ms)
            .map_err(|_| InvalidEnrollment)?;
        let host = P256Spki::new(member.host_spki()).map_err(|_| InvalidEnrollment)?;
        Ok(SelectedWorkspaceRead {
            pin: PeerPin::new(Role::Host, host),
            ready,
        })
    }
}

pub struct SelectedWorkspaceRead {
    pin: PeerPin,
    ready: cc_desk_remote_security::workspace_rendezvous::VerifiedWorkspaceReady,
}

impl SelectedWorkspaceRead {
    pub async fn fetch<S>(
        self,
        io: Unbound<S>,
        identity: LocalIdentity,
        route_tunnel: [u8; 16],
        cancel: CancelToken,
    ) -> Result<Vec<cc_desk_remote_security::workspace_display::WorkspaceProjectRow>, ReadError>
    where
        S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    {
        cc_desk_remote_security::workspace_read_channel::fetch_verified(
            io,
            identity,
            self.pin,
            route_tunnel,
            self.ready,
            cancel,
        )
        .await
    }
}

impl VerifiedCatalog {
    pub fn id(&self) -> [u8; 16] {
        self.id
    }
    pub fn digest(&self) -> [u8; 32] {
        self.digest
    }
    pub fn expires_unix_ms(&self) -> u64 {
        self.expires_unix_ms
    }
    pub fn offers(&self) -> &[VerifiedOffer] {
        &self.offers
    }
}
impl VerifiedOffer {
    pub fn role(&self) -> DataRole {
        self.role
    }
    pub fn id(&self) -> [u8; 16] {
        self.id
    }
    pub fn scope(&self) -> &SessionScope {
        &self.scope
    }
    pub fn label(&self) -> &str {
        &self.label
    }
}

fn acceptable_label(label: &str) -> bool {
    !label.trim().is_empty() && label.len()<=48 && !label.chars().any(|c|
        c.is_control() || matches!(c,'/'|'\\'|':'|'\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}'))
}

pub fn verify_catalog(
    member: &RestoredMembership,
    outer: &str,
    relay_digest: [u8; 32],
    now_unix_ms: u64,
) -> Result<VerifiedCatalog, InvalidEnrollment> {
    let hash = digest::digest(&digest::SHA256, outer.as_bytes());
    if hash.as_ref() != relay_digest {
        return Err(InvalidEnrollment);
    }
    let (payload, sig) = read_envelope(outer)?;
    verify_signature(
        member.host_spki(),
        &signed_message(CATALOG_DOMAIN, &payload),
        &sig,
    )?;
    let dto: CatalogDto = serde_json::from_slice(&payload).map_err(|_| InvalidEnrollment)?;
    let tunnel = lower_hex(&dto.tunnel)?;
    let endpoint_binding = lower_hex(&dto.endpoint_binding)?;
    let expires_unix_ms = nonzero_decimal(&dto.expires_unix_ms)?;
    if dto.version != 1
        || &dto.relay_origin != member.origin()
        || tunnel != member.tunnel()
        || endpoint_binding != member.endpoint_binding()
        || dto.offers.len() > MAX_OFFERS
        || expires_unix_ms <= now_unix_ms
        || expires_unix_ms - now_unix_ms > MAX_CATALOG_TTL_MS
    {
        return Err(InvalidEnrollment);
    }
    let mut offers: Vec<VerifiedOffer> = Vec::with_capacity(dto.offers.len());
    for dto in dto.offers {
        let id = lower_hex(&dto.offer_id)?;
        let scope = SessionScope {
            session: dto.session,
            run: dto.run,
            generation: dto.generation,
        };
        encode_scope(&scope).map_err(|_| InvalidEnrollment)?;
        if !acceptable_label(&dto.label)
            || offers.iter().any(|old| old.id == id || old.scope == scope)
        {
            return Err(InvalidEnrollment);
        }
        offers.push(VerifiedOffer {
            role: dto.role,
            id,
            scope,
            label: dto.label,
        });
    }
    Ok(VerifiedCatalog {
        route: dto.relay_origin,
        tunnel,
        endpoint_binding,
        id: lower_hex(&dto.catalog_id)?,
        digest: relay_digest,
        expires_unix_ms,
        offers,
    })
}

const READY_DOMAIN: &[u8] = b"cc-desk.native-pairing.share-ready.v1\0";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadyDto {
    #[serde(default = "observer", deserialize_with = "role")]
    role: DataRole,
    version: u8,
    relay_origin: CanonicalOrigin,
    tunnel: String,
    endpoint_binding: String,
    catalog_digest: String,
    offer_id: String,
    selection_id: String,
    session: String,
    run: String,
    generation: String,
    expires_unix_ms: String,
}

pub struct VerifiedShare {
    pub(crate) role: DataRole,
    pub(crate) route: CanonicalOrigin,
    pub(crate) tunnel: [u8; 16],
    pub(crate) endpoint_binding: [u8; 32],
    pub(crate) host_spki: [u8; 91],
    pub(crate) scope: SessionScope,
    pub(crate) expires_unix_ms: u64,
}

/// Verify the original Host's explicit readiness, independent of the Relay
/// pending/acknowledgement. Match exact selection nonce, offer and scope.
pub fn verify_ready(
    member: &RestoredMembership,
    catalog: &VerifiedCatalog,
    offer: [u8; 16],
    selection: [u8; 16],
    outer: &str,
    now_unix_ms: u64,
) -> Result<VerifiedShare, InvalidEnrollment> {
    if selection == [0; 16]
        || catalog.expires_unix_ms <= now_unix_ms
        || member.origin() != &catalog.route
        || member.tunnel() != catalog.tunnel
        || member.endpoint_binding() != catalog.endpoint_binding
    {
        return Err(InvalidEnrollment);
    }
    let expected = catalog
        .offers
        .iter()
        .find(|p| p.id == offer)
        .ok_or(InvalidEnrollment)?;
    let (payload, sig) = read_envelope(outer)?;
    verify_signature(
        member.host_spki(),
        &signed_message(READY_DOMAIN, &payload),
        &sig,
    )?;
    let dto: ReadyDto = serde_json::from_slice(&payload).map_err(|_| InvalidEnrollment)?;
    let expires = nonzero_decimal(&dto.expires_unix_ms)?;
    let scope = SessionScope {
        session: dto.session,
        run: dto.run,
        generation: dto.generation,
    };
    if dto.version != 1
        || dto.role != expected.role
        || dto.relay_origin != catalog.route
        || lower_hex::<16>(&dto.tunnel)? != catalog.tunnel
        || lower_hex::<32>(&dto.endpoint_binding)? != catalog.endpoint_binding
        || lower_hex::<32>(&dto.catalog_digest)? != catalog.digest
        || lower_hex::<16>(&dto.offer_id)? != offer
        || lower_hex::<16>(&dto.selection_id)? != selection
        || scope != expected.scope
        || expires <= now_unix_ms
        || expires > catalog.expires_unix_ms
    {
        return Err(InvalidEnrollment);
    }
    Ok(VerifiedShare {
        role: dto.role,
        route: dto.relay_origin,
        tunnel: catalog.tunnel,
        endpoint_binding: catalog.endpoint_binding,
        host_spki: *member.host_spki(),
        scope,
        expires_unix_ms: expires,
    })
}

fn observer() -> DataRole {
    DataRole::Observer
}
fn role<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DataRole, D::Error> {
    DataRole::deserialize(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use ring::{
        rand::SystemRandom,
        signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
    };
    use serde_json::{Value, json};

    include!("workspace_relay_acceptance.rs");

    fn envelope(key: &EcdsaKeyPair, domain: &[u8], dto: Value) -> String {
        let payload = serde_json::to_vec(&dto).unwrap();
        let sig = key
            .sign(&SystemRandom::new(), &signed_message(domain, &payload))
            .unwrap();
        URL_SAFE_NO_PAD.encode(
            serde_json::to_vec(&json!({"payloadB64":URL_SAFE_NO_PAD.encode(payload),
            "signatureB64":URL_SAFE_NO_PAD.encode(sig.as_ref())}))
            .unwrap(),
        )
    }
    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|n| format!("{n:02x}")).collect()
    }
    fn test_identity(
        role: cc_desk_remote_security::Role,
    ) -> (
        EcdsaKeyPair,
        [u8; 91],
        cc_desk_remote_security::PeerPin,
        cc_desk_remote_security::LocalIdentity,
    ) {
        use cc_desk_remote_security::{LocalIdentity, P256Spki, PeerPin};
        use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

        let rng = SystemRandom::new();
        let pkcs = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs.as_ref(), &rng)
            .unwrap();
        let signer = rustls::crypto::ring::sign::any_supported_type(&PrivateKeyDer::Pkcs8(
            PrivatePkcs8KeyDer::from(pkcs.as_ref()),
        ))
        .unwrap();
        let der: [u8; 91] = signer.public_key().unwrap().as_ref().try_into().unwrap();
        let pin = P256Spki::new(&der).unwrap();
        (
            key,
            der,
            PeerPin::new(role, pin.clone()),
            LocalIdentity::new(role, pin, signer).unwrap(),
        )
    }

    #[tokio::test]
    async fn exact_phone_fetches_projects_only_while_approved() {
        use cc_desk_remote_security::{
            Role, Unbound, cancellation,
            workspace_display::{WorkspaceProvider, project_display_rows},
            workspace_read_channel::{WorkspacePair, serve},
            workspace_rendezvous::{WorkspaceOffer, readiness_envelope},
        };
        use std::{cell::Cell, future::ready};

        for approved in [true, false] {
            let (host_key, host_der, host_pin, host) = test_identity(Role::Host);
            let (_, phone_der, phone_pin, phone) = test_identity(Role::Client);
            let member = crate::enrollment::test_pinned_catalogue_membership(host_der, phone_der);
            let pair = WorkspacePair {
                host: host_pin.endpoint_id(),
                phone: phone_pin.endpoint_id(),
            };
            let sign = |message: &[u8]| {
                host_key
                    .sign(&SystemRandom::new(), message)
                    .unwrap()
                    .as_ref()
                    .try_into()
                    .unwrap()
            };
            let offer = WorkspaceOffer {
                pair,
                membership_binding: member.endpoint_binding(),
                tunnel: member.tunnel(),
                offer: [3; 16],
            };
            let signed = offer.envelope(5000, sign(&offer.signing_bytes(5000)));
            let digest = digest::digest(&digest::SHA256, signed.as_bytes())
                .as_ref()
                .try_into()
                .unwrap();
            assert!(verify_catalogue_route_offer(&member, &signed, digest, 1000).is_err());
            let nonce = [4; 16];
            let selection = offer.select(digest, nonce);
            let ack = readiness_envelope(4000, sign(&selection.signing_bytes(4000)));
            let proof = verify_workspace_route_offer(&member, &signed, digest, 1000)
                .unwrap()
                .select(&member, nonce, &ack, 1001)
                .unwrap();

            let projected =
                project_display_rows([("North Lab", &[WorkspaceProvider::Codex][..])]).unwrap();
            let permit = Cell::new(true);
            let (a, b) = tokio::io::duplex(8192);
            let (_h, hc) = cancellation();
            let (_p, pc) = cancellation();
            let (host_result, phone_result) = tokio::join!(
                serve(
                    Unbound::new(a),
                    host,
                    phone_pin,
                    pair,
                    hc,
                    |seen| ready(seen == pair && permit.get()),
                    || {
                        permit.set(approved);
                        ready(Ok(projected.clone()))
                    }
                ),
                proof.fetch(Unbound::new(b), phone, member.tunnel(), pc),
            );
            if approved {
                assert_eq!(host_result, Ok(()));
                assert_eq!(phone_result, Ok(projected));
            } else {
                assert_eq!(host_result, Err(ReadError::Denied));
                assert!(phone_result.is_err());
            }
        }
    }

    #[tokio::test]
    async fn selected_catalogue_reads_only_from_the_paired_desktop() {
        use cc_desk_remote_security::{
            Role, Unbound, cancellation,
            catalogue_read_channel::{CataloguePair, serve},
            catalogue_rendezvous::{CatalogueOffer, CatalogueReady},
            session_catalogue::{DisplayLifecycle, DisplayRow, ListMode},
        };
        let rng = SystemRandom::new();
        let (host_key, host_der, host_pin, host_id) = test_identity(Role::Host);
        let (_, client_der, client_pin, client_id) = test_identity(Role::Client);
        let member = crate::enrollment::test_pinned_catalogue_membership(host_der, client_der);
        let pair = CataloguePair {
            host: host_pin.endpoint_id(),
            client: client_pin.endpoint_id(),
        };
        let sign = |message: &[u8]| {
            host_key
                .sign(&rng, message)
                .unwrap()
                .as_ref()
                .try_into()
                .unwrap()
        };

        let project_offer = cc_desk_remote_security::workspace_rendezvous::WorkspaceOffer {
            pair: cc_desk_remote_security::workspace_read_channel::WorkspacePair {
                host: pair.host,
                phone: pair.client,
            },
            tunnel: member.tunnel(),
            membership_binding: member.endpoint_binding(),
            offer: [19; 16],
        };
        let project_wire = project_offer.envelope(5000, sign(&project_offer.signing_bytes(5000)));
        let project_digest = digest::digest(&digest::SHA256, project_wire.as_bytes())
            .as_ref()
            .try_into()
            .unwrap();
        let selected_nonce = [29; 16];
        let selected = project_offer.select(project_digest, selected_nonce);
        let project_ready = cc_desk_remote_security::workspace_rendezvous::readiness_envelope(
            4000,
            sign(&selected.signing_bytes(4000)),
        );
        let (_, other_der, _, _) = test_identity(Role::Client);
        let other_member = crate::enrollment::test_pinned_catalogue_membership(host_der, other_der);
        assert!(
            verify_workspace_route_offer(&other_member, &project_wire, project_digest, 1000)
                .is_err()
        );
        assert!(
            verify_workspace_route_offer(&member, &project_wire, project_digest, 1000)
                .unwrap()
                .select(&other_member, selected_nonce, &project_ready, 1000)
                .is_err()
        );
        assert!(
            verify_workspace_route_offer(&member, &project_wire, project_digest, 1000)
                .unwrap()
                .select(&member, selected_nonce, &project_ready, 1000)
                .is_ok()
        );

        let offer = CatalogueOffer {
            tunnel: member.tunnel(),
            endpoint_binding: member.endpoint_binding(),
            offer: [8; 16],
            expires_unix_ms: 5_000,
        };
        let offer_wire = offer.envelope(sign(&offer.signing_message()));
        let digest = digest::digest(&digest::SHA256, offer_wire.as_bytes())
            .as_ref()
            .try_into()
            .unwrap();
        let offer = verify_catalogue_route_offer(&member, &offer_wire, digest, 1_000).unwrap();
        // 桌面不会在签名 offer 的最后十秒接受新选择；手机只能重读，
        // 且以任一方较早的过期时间为准。
        let response = |expires_unix_ms, envelope: &str| {
            cc_desk_remote_transport::wss::PhoneShareResponse::Shares {
                tunnel: "test".into(),
                catalog_digest: hex(&digest),
                catalog_envelope: envelope.into(),
                expires_unix_ms,
            }
        };
        use cc_desk_remote_transport::wss::PhoneShareResponse;
        assert!(matches!(
            ordinary_offer_for_poll(&member, response(60_000, &offer_wire), 1_000),
            PhoneShareResponse::SharesEmpty { .. }
        ));
        assert!(matches!(
            ordinary_offer_for_poll(&member, response(60_000, "corrupt"), 1_000),
            PhoneShareResponse::Shares { .. }
        ));

        let nonce = [9; 16];
        let ready = CatalogueReady {
            selection: offer.selection(nonce),
            expires_unix_ms: 4_000,
        };
        let wire = ready.envelope(sign(&ready.signing_message()));

        assert!(prepare_catalogue_read(&member, &offer, [10; 16], &wire, 1_000).is_err());
        assert!(prepare_catalogue_read(&member, &offer, nonce, &wire, 4_000).is_err());
        let (_, _, _, unpaired) = test_identity(Role::Client);
        let denied = prepare_catalogue_read(&member, &offer, nonce, &wire, 1_000).unwrap();
        let (unused, _peer) = tokio::io::duplex(64);
        let (_cancel, token) = cancellation();
        assert_eq!(
            denied
                .fetch(
                    Unbound::new(unused),
                    unpaired,
                    member.tunnel(),
                    1_000,
                    token,
                    ListMode::Sessions
                )
                .await,
            Err(cc_desk_remote_security::catalogue_read_channel::ReadError::Denied),
        );

        let selected = prepare_catalogue_read(&member, &offer, nonce, &wire, 1_000).unwrap();
        let (a, b) = tokio::io::duplex(8192);
        let (_ha, hc) = cancellation();
        let (_ca, cc) = cancellation();
        let expected = DisplayRow {
            lifecycle: DisplayLifecycle::Closed,
            title: "Closed session".into(),
        };
        let (served, rows) = tokio::join!(
            serve(
                Unbound::new(a),
                host_id,
                client_pin,
                pair,
                hc,
                |candidate| std::future::ready(candidate == pair),
                |mode| {
                    assert_eq!(mode, ListMode::Sessions);
                    std::future::ready(Ok(vec![expected.clone()]))
                }
            ),
            selected.fetch(
                Unbound::new(b),
                client_id,
                member.tunnel(),
                1_000,
                cc,
                ListMode::Sessions
            ),
        );
        assert_eq!(served, Ok(()));
        assert_eq!(rows.unwrap(), vec![expected]);
    }

    #[test]
    fn real_p256_offer_and_ready_are_bound_to_role_exact_scope_selection_and_tunnel() {
        let rng = SystemRandom::new();
        let pkcs = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs.as_ref(), &rng)
            .unwrap();
        let der=[b"\x30\x59\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08\x2a\x86\x48\xce\x3d\x03\x01\x07\x03\x42\x00".as_slice(),
            key.public_key().as_ref()].concat().try_into().unwrap();
        let member = crate::enrollment::test_pinned_membership(der);
        let offer = [8u8; 16];
        let chosen = [9u8; 16];
        let mut offer_dto = json!({"offerId":hex(&offer),"session":"11".repeat(16),"run":"original","generation":"3","label":"Shared","role":"Controller"});
        let catalog_dto = |offer: Value| {
            json!({"version":1,"relayOrigin":member.origin().as_str(),"tunnel":hex(&member.tunnel()),
            "endpointBinding":hex(&member.endpoint_binding()),"catalogId":"10".repeat(16),"offers":[offer],"expiresUnixMs":"55000"})
        };
        let checked_catalog = |offer: Value| {
            let blob = envelope(&key, CATALOG_DOMAIN, catalog_dto(offer));
            let digest = digest::digest(&digest::SHA256, blob.as_bytes())
                .as_ref()
                .try_into()
                .unwrap();
            verify_catalog(&member, &blob, digest, 1000).unwrap()
        };
        let catalog = checked_catalog(offer_dto.clone());
        assert_eq!(catalog.offers()[0].role(), DataRole::Controller);
        let ready = json!({"version":1,"relayOrigin":member.origin().as_str(),"tunnel":hex(&member.tunnel()),
            "endpointBinding":hex(&member.endpoint_binding()),"catalogDigest":hex(&catalog.digest()),"offerId":hex(&offer),
            "selectionId":hex(&chosen),"session":"11".repeat(16),"run":"original","generation":"3","role":"Controller","expiresUnixMs":"54000"});
        let online = |dto: Value, selection: [u8; 16]| {
            verify_ready(
                &member,
                &catalog,
                offer,
                selection,
                &envelope(&key, READY_DOMAIN, dto),
                1000,
            )
        };
        assert_eq!(
            online(ready.clone(), chosen).unwrap().role,
            DataRole::Controller
        );
        for (k, v) in [
            ("role", json!("Observer")),
            ("generation", json!("4")),
            ("tunnel", json!("ff".repeat(16))),
        ] {
            let mut bad = ready.clone();
            bad[k] = v;
            assert!(online(bad, chosen).is_err());
        }
        assert!(online(ready, [99; 16]).is_err());
        offer_dto.as_object_mut().unwrap().remove("role");
        assert_eq!(
            checked_catalog(offer_dto).offers()[0].role(),
            DataRole::Observer
        );
    }
}

#[cfg(any(target_os = "android", test))]
pub(crate) fn verify_prepared_controller_catalogue(
    member: &RestoredMembership,
    envelope: &str,
    digest: [u8; 32],
    offer_id: [u8; 16],
    now: u64,
) -> Result<VerifiedCatalog, InvalidEnrollment> {
    let catalogue = verify_catalog(member, envelope, digest, now)?;
    match catalogue.offers() {
        [offer]
            if offer.id() == offer_id
                && offer.role() == cc_desk_remote_client::ClientRole::Controller =>
        {
            Ok(catalogue)
        }
        _ => Err(InvalidEnrollment),
    }
}

#[cfg(any(target_os = "android", test))]
pub(crate) fn verify_workbench_offer_for(
    member: &RestoredMembership,
    wire: &str,
    digest: [u8; 32],
    now: u64,
) -> Result<cc_desk_remote_security::workspace_rendezvous::VerifiedWorkbenchOffer, InvalidEnrollment>
{
    let host = P256Spki::new(member.host_spki()).map_err(|_| InvalidEnrollment)?;
    cc_desk_remote_security::workspace_rendezvous::verify_workbench_offer(
        &host,
        member.catalogue_client_id()?,
        member.endpoint_binding(),
        member.tunnel(),
        digest,
        wire,
        now,
    )
    .map_err(|_| InvalidEnrollment)
}

#[cfg(any(target_os = "android", test))]
pub(crate) fn ordinary_offer_for_poll(
    member: &RestoredMembership,
    response: cc_desk_remote_transport::wss::PhoneShareResponse,
    now: u64,
) -> cc_desk_remote_transport::wss::PhoneShareResponse {
    use cc_desk_remote_security::catalogue_rendezvous::CATALOGUE_SELECTION_MIN_REMAINING_MS;
    use cc_desk_remote_transport::wss::PhoneShareResponse;
    if let PhoneShareResponse::Shares {
        tunnel,
        catalog_digest,
        catalog_envelope,
        expires_unix_ms,
        ..
    } = &response
    {
        let expires = lower_hex(catalog_digest).ok().and_then(|digest| {
            verify_workbench_offer_for(member, catalog_envelope, digest, now)
                .map(|offer| {
                    (
                        offer.expires_unix_ms(),
                        cc_desk_remote_security::workspace_rendezvous::MIN_WORKBENCH_SELECTION_MS,
                    )
                })
                .or_else(|_| {
                    verify_catalogue_route_offer(member, catalog_envelope, digest, now).map(
                        |offer| {
                            (
                                offer.expires_unix_ms(),
                                CATALOGUE_SELECTION_MIN_REMAINING_MS,
                            )
                        },
                    )
                })
                .ok()
        });
        if expires.is_some_and(|(expires, minimum)| {
            expires.min(*expires_unix_ms).saturating_sub(now) < minimum
        }) {
            // 只重复无副作用的列表读取，不选择即将退役的已验证路径。
            return PhoneShareResponse::SharesEmpty {
                tunnel: tunnel.clone(),
            };
        }
    }
    response
}

/// A newly paired phone may receive its receipt before the host publishes.
/// Retry only a validated empty reply. Errors never trigger a second request.
#[cfg(any(target_os = "android", test))]
pub(crate) async fn await_ordinary_offer<F, Fut, E>(
    mut get: F,
) -> Result<cc_desk_remote_transport::wss::PhoneShareResponse, E>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<cc_desk_remote_transport::wss::PhoneShareResponse, E>>,
{
    use cc_desk_remote_transport::wss::PhoneShareResponse;
    use std::time::Duration;
    use tokio::time::{Instant, sleep, timeout_at};

    let deadline = Instant::now() + Duration::from_secs(8);
    let mut reply = get().await?;
    while matches!(reply, PhoneShareResponse::SharesEmpty { .. }) {
        let Ok(next) = timeout_at(deadline, async {
            sleep(Duration::from_secs(1)).await;
            if Instant::now() >= deadline {
                return None;
            }
            Some(get().await)
        })
        .await
        else {
            break;
        };
        match next {
            Some(value) => reply = value?,
            None => break,
        }
    }
    Ok(reply)
}

#[cfg(test)]
mod offer_wait_tests {
    use super::await_ordinary_offer;
    use cc_desk_remote_transport::wss::PhoneShareResponse;
    use std::{cell::Cell, future::ready, time::Duration};

    #[tokio::test]
    async fn returns_an_offer_published_after_the_first_empty_reply() {
        let calls = Cell::new(0);
        let response = await_ordinary_offer(|| {
            calls.set(calls.get() + 1);
            ready(Ok::<_, ()>(if calls.get() == 1 {
                PhoneShareResponse::SharesEmpty {
                    tunnel: "test".into(),
                }
            } else {
                PhoneShareResponse::Shares {
                    tunnel: "test".into(),
                    catalog_digest: String::new(),
                    catalog_envelope: String::new(),
                    expires_unix_ms: 1,
                }
            }))
        })
        .await;
        assert!(matches!(response, Ok(PhoneShareResponse::Shares { .. })));
        assert_eq!(calls.get(), 2);
    }

    #[tokio::test]
    async fn does_not_retry_a_transport_error() {
        let calls = Cell::new(0);
        let response = await_ordinary_offer(|| {
            calls.set(calls.get() + 1);
            ready(Err("transport"))
        })
        .await;
        assert!(matches!(response, Err("transport")));
        assert_eq!(calls.get(), 1);
    }

    #[tokio::test]
    async fn dropping_the_wait_prevents_the_next_request() {
        let calls = Cell::new(0);
        let response = tokio::time::timeout(
            Duration::from_millis(20),
            await_ordinary_offer(|| {
                calls.set(calls.get() + 1);
                ready(Ok::<_, ()>(PhoneShareResponse::SharesEmpty {
                    tunnel: "test".into(),
                }))
            }),
        )
        .await;
        assert!(response.is_err());
        assert_eq!(calls.get(), 1);
    }
}
