//! Retained Android catalog and precise selection owner.
use crate::{
    ObserverHandle, cancel,
    enrollment::{RestoredMembership, lower_hex, restore_membership},
    keystore::{AndroidDurableStore, open_roles},
    shares::{
        prepare_catalogue_read, verify_catalog, verify_catalogue_route_offer_for, verify_ready,
        verify_workspace_route_offer,
    },
};
use cc_desk_remote_record::appbind::CanonicalOrigin;
use cc_desk_remote_security::{
    self as security, ClientGrantState, GrantError, LocalIdentity,
    catalogue_rendezvous::VerifiedCatalogueOffer,
    session_catalogue::{DisplayRow, ListMode},
    workspace_display::{WorkspaceProjectRow, encode_project_snapshot},
    workspace_rendezvous::WorkbenchIntent,
};
use cc_desk_remote_transport::{
    self as transport,
    wss::{
        EnrollmentError, PhoneShareCommand, PhoneShareResponse, RelayAdmissionIdentity, RelayMode,
        ShareSelectionKey, request_phone_shares,
    },
};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JValue},
};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    net::ToSocketAddrs,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::watch;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum ReadPurpose {
    Shares,
    Management,
    Projects,
    Launch,
    History(security::workbench_history::HistoryRequest),
}

pub(crate) struct Inputs {
    pub local: [u8; 16],
    pub origin: CanonicalOrigin,
    pub endpoint: [u8; 91],
    pub relay: [u8; 91],
    pub approval: [u8; 91],
    pub mode: ListMode,
    pub purpose: ReadPurpose,
}

enum Phase {
    Loading,
    Offers(Vec<([u8; 16], String, &'static str)>, u64),
    Waiting,
    Viewing(ObserverHandle),
    Catalogue(Vec<DisplayRow>),
    Workbench(security::workbench_channel::Overview),
    CataloguePreparing,
    Projects(Vec<WorkspaceProjectRow>),
    LaunchChoices(Vec<security::workbench_launch::LaunchChoice>),
    History(security::workbench_history::TranscriptPage),
    ManagementInventory(Vec<security::session_management_channel::ManagementRow>),
    ManagementProjection(String),
    Management(security::session_management_channel::ManagementOutcome),
    Failed,
    Closed,
}
struct Task {
    id: i64,
    local: [u8; 16],
    stop: watch::Sender<bool>,
    choice: watch::Sender<Option<[u8; 16]>>,
    management_choice:
        watch::Sender<Option<security::session_management_channel::ManagementRequest>>,
    phase: Arc<Mutex<Phase>>,
    worker: JoinHandle<bool>,
}
type PhaseRef = Arc<Mutex<Phase>>;
static TASKS: Mutex<(i64, Vec<Task>, bool)> = Mutex::new((0, Vec::new(), false));
type UsedWorkbenchOffer = ([u8; 16], [u8; 32]);
static USED_WORKBENCH_OFFERS: Mutex<Vec<UsedWorkbenchOffer>> = Mutex::new(Vec::new());

fn note_workbench_selection(tunnel: [u8; 16], digest: [u8; 32]) {
    if let Ok(mut used) = USED_WORKBENCH_OFFERS.lock() {
        used.retain(|(id, _)| *id != tunnel);
        if used.len() >= 16 {
            used.remove(0);
        }
        used.push((tunnel, digest));
    }
}

fn fresh_workbench_offer(
    member: &RestoredMembership,
    reply: PhoneShareResponse,
    now: u64,
) -> PhoneShareResponse {
    if let PhoneShareResponse::Shares {
        tunnel,
        catalog_digest,
        catalog_envelope,
        ..
    } = &reply
    {
        if let Ok(digest) = lower_hex(catalog_digest) {
            if USED_WORKBENCH_OFFERS
                .lock()
                .ok()
                .is_some_and(|used| used.contains(&(member.tunnel(), digest)))
                && crate::shares::verify_workbench_offer_for(member, catalog_envelope, digest, now)
                    .is_ok()
            {
                return PhoneShareResponse::SharesEmpty {
                    tunnel: tunnel.clone(),
                };
            }
        }
    }
    crate::shares::ordinary_offer_for_poll(member, reply, now)
}

fn now() -> Option<u64> {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_millis(),
    )
    .ok()
}
pub(crate) fn begin(vm: JavaVM, facade: GlobalRef, input: Inputs) -> Option<i64> {
    let mut r = TASKS.lock().ok()?;
    if r.2 {
        return None;
    }
    if let Some(i) = r.1.iter().position(|t| t.local == input.local) {
        if !r.1[i].worker.is_finished() {
            return None;
        }
        let prior = r.1.remove(i);
        if !matches!(prior.worker.join(), Ok(true)) {
            r.2 = true;
            return None;
        }
    }
    if r.1.len() >= 4 {
        let idx = r.1.iter().position(|t| t.worker.is_finished())?;
        if !matches!(r.1.remove(idx).worker.join(), Ok(true)) {
            r.2 = true;
            return None;
        }
    }
    let id = r.0.checked_add(1)?;
    let local = input.local;
    let (stop, rx) = watch::channel(false);
    let (choice, chosen) = watch::channel(None);
    let (management_choice, selection) = watch::channel(None);
    let phase = Arc::new(Mutex::new(Phase::Loading));
    let original = phase.clone();
    let worker = thread::Builder::new()
        .name("ccdesk-share".into())
        .spawn(move || run(vm, facade, input, (id, original), rx, chosen, selection))
        .ok()?;
    r.0 = id;
    r.1.push(Task {
        id,
        local,
        stop,
        choice,
        management_choice,
        phase,
        worker,
    });
    Some(id)
}
fn find(
    id: i64,
) -> Option<(
    PhaseRef,
    watch::Sender<bool>,
    watch::Sender<Option<[u8; 16]>>,
)> {
    let r = TASKS.lock().ok()?;
    let t = r.1.iter().find(|t| t.id == id)?;
    Some((t.phase.clone(), t.stop.clone(), t.choice.clone()))
}
pub(crate) fn state(id: i64) -> i32 {
    let Some((p, _, _)) = find(id) else { return 0 };
    p.lock()
        .map(|p| match &*p {
            Phase::Closed => 0,
            Phase::Loading => 1,
            Phase::Offers(..) => 2,
            Phase::Failed => 3,
            Phase::Waiting => 4,
            Phase::Viewing(_) => 5,
            Phase::Catalogue(_) | Phase::Workbench(_) => 6,
            Phase::Management(_) => 7,
            Phase::ManagementInventory(_) => 8,
            Phase::ManagementProjection(_) => 9,
            Phase::CataloguePreparing => 10,
            Phase::Projects(_) => 11,
            Phase::LaunchChoices(_) => 12,
            Phase::History(_) => 13,
        })
        .unwrap_or(0)
}
pub(crate) fn offers(id: i64) -> Option<String> {
    let (p, _, _) = find(id)?;
    let p = p.lock().ok()?;
    let Phase::Offers(items, expires) = &*p else {
        return None;
    };
    if now()? >= *expires {
        return None;
    }
    serde_json::to_string(&items.iter().map(|(offer,label,role)|serde_json::json!({"id":offer.iter().map(|n|format!("{n:02x}")).collect::<String>(),"label":label,"role":role})).collect::<Vec<_>>()).ok()
}
pub(crate) fn catalogue_rows(id: i64) -> Option<String> {
    let (p, _, _) = find(id)?;
    let p = p.lock().ok()?;
    match &*p {
        Phase::Catalogue(rows) => serde_json::to_string(rows).ok(),
        Phase::Workbench(view) => serde_json::to_string(&view.sessions).ok(),
        _ => None,
    }
}

pub(crate) fn project_rows(id: i64) -> Option<String> {
    let (p, stop, _) = find(id)?;
    let p = p.lock().ok()?;
    let rows = match &*p {
        Phase::Projects(rows) => rows,
        Phase::Workbench(view) => &view.projects,
        _ => return None,
    };
    if *stop.borrow() {
        return None;
    }
    String::from_utf8(encode_project_snapshot(rows).ok()?).ok()
}

pub(crate) fn launch_choices(id: i64) -> Option<String> {
    let (p, stop, _) = find(id)?;
    let p = p.lock().ok()?;
    let Phase::LaunchChoices(choices) = &*p else {
        return None;
    };
    if *stop.borrow() {
        return None;
    }
    serde_json::to_string(choices).ok()
}

pub(crate) fn history_page(id: i64) -> Option<String> {
    let (phase, stop, _) = find(id)?;
    let phase = phase.lock().ok()?;
    let Phase::History(page) = &*phase else {
        return None;
    };
    if *stop.borrow() {
        return None;
    }
    serde_json::to_string(page).ok()
}

pub(crate) fn management_rows(id: i64) -> Option<String> {
    let (p, _, _) = find(id)?;
    let p = p.lock().ok()?;
    let Phase::ManagementInventory(rows) = &*p else {
        return None;
    };
    serde_json::to_string(rows).ok()
}

pub(crate) fn submit_management(
    id: i64,
    request: security::session_management_channel::ManagementRequest,
) -> Option<()> {
    let tasks = TASKS.lock().ok()?;
    let task = tasks.1.iter().find(|task| task.id == id)?;
    let mut phase = task.phase.lock().ok()?;
    let Phase::ManagementInventory(rows) = &*phase else {
        return None;
    };
    if *task.stop.borrow()
        || !rows.iter().any(|row| {
            row.reference == request.reference
                && (!row.archived
                    || matches!(
                        &request.action,
                        security::session_management::ManagementAction::Restore
                    ))
        })
    {
        return None;
    }
    task.management_choice.send(Some(request)).ok()?;
    *phase = Phase::Waiting;
    Some(())
}

pub(crate) fn management_projection(id: i64) -> Option<String> {
    let (phase, stop, _) = find(id)?;
    let phase = phase.lock().ok()?;
    if *stop.borrow() {
        return None;
    }
    match &*phase {
        Phase::ManagementProjection(frame) => Some(frame.clone()),
        _ => None,
    }
}

pub(crate) fn management_result(id: i64) -> Option<i32> {
    let (p, _, _) = find(id)?;
    let p = p.lock().ok()?;
    let Phase::Management(outcome) = &*p else {
        return None;
    };
    Some(*outcome as i32)
}

pub(crate) fn choose(id: i64, raw: &str) -> Option<()> {
    let offer = lower_hex::<16>(raw).ok()?;
    let (p, s, tx) = find(id)?;
    let mut p = p.lock().ok()?;
    let allowed = match &*p {
        Phase::Offers(items, expires) => {
            now()? < *expires && items.iter().any(|(x, _, _)| *x == offer)
        }
        Phase::LaunchChoices(choices) => choices.iter().any(|row| row.reference == offer),
        _ => false,
    };
    if *s.borrow() || !allowed {
        return None;
    }
    tx.send(Some(offer)).ok()?;
    *p = Phase::Waiting;
    Some(())
}
pub(crate) fn viewer(id: i64) -> Option<i64> {
    let (p, _, _) = find(id)?;
    let p = p.lock().ok()?;
    if let Phase::Viewing(v) = *p {
        Some(v.token())
    } else {
        None
    }
}
pub(crate) fn stop(id: i64) {
    if let Some((p, tx, _)) = find(id) {
        if let Ok(mut p) = p.lock() {
            tx.send_replace(true);
            if let Phase::Viewing(v) = *p {
                cancel(v.token());
            }
            *p = Phase::Closed;
        }
    }
}
fn publish(p: &Mutex<Phase>, stop: &watch::Receiver<bool>, next: Phase) -> Option<()> {
    let mut p = p.lock().ok()?;
    if *stop.borrow() {
        return None;
    }
    *p = next;
    Some(())
}
async fn bounded<T>(stop: &mut watch::Receiver<bool>, f: impl Future<Output = T>) -> Option<T> {
    if *stop.borrow_and_update() || stop.has_changed().is_err() {
        return None;
    }
    tokio::select! {biased; _=stop.changed()=>None,v=f=>Some(v)}
}

enum ManagementResult {
    Outcome(security::session_management_channel::ManagementOutcome),
    Controller([u8; 16]),
}

/// Only the native enrollment owner can supply these Keystore-backed roles.
#[allow(clippy::too_many_arguments)]
async fn invoke_published_management(
    member: &RestoredMembership,
    key: &RelayAdmissionIdentity,
    point: &[u8; 65],
    addr: std::net::SocketAddr,
    signed_offer: &str,
    digest: [u8; 32],
    relay_expiry: u64,
    identity: LocalIdentity,
    mode: ListMode,
    phase: &Mutex<Phase>,
    selected: &mut watch::Receiver<Option<security::session_management_channel::ManagementRequest>>,
    stop: &mut watch::Receiver<bool>,
) -> Option<ManagementResult> {
    use management::{ChannelError, ManagementOutcome};
    use security::{P256Spki, PeerPin, Role, session_management_channel as management};

    let host = P256Spki::new(member.host_spki()).ok()?;
    let phone = member.catalogue_client_id().ok()?;
    if identity.role() != Role::Client || identity.endpoint_id() != phone {
        return None;
    }
    let expiry = now()?;
    if relay_expiry <= expiry {
        return None;
    }
    enum Offer {
        Workbench(security::workspace_rendezvous::VerifiedWorkbenchOffer),
        Legacy(management::VerifiedManagementOffer),
    }
    let offer =
        match crate::shares::verify_workbench_offer_for(member, signed_offer, digest, expiry) {
            Ok(proof) => Offer::Workbench(proof),
            Err(_) => Offer::Legacy(
                management::verify_offer(
                    &host,
                    member.tunnel(),
                    member.endpoint_binding(),
                    phone,
                    digest,
                    signed_offer,
                    expiry,
                )
                .ok()?,
            ),
        };
    let mut nonce = [0; 16];
    SystemRandom::new().fill(&mut nonce).ok()?;
    if matches!(&offer, Offer::Workbench(_)) {
        nonce = WorkbenchIntent::Manage.bind(nonce);
    }
    if nonce == [0; 16] {
        return None;
    }
    let selection = ShareSelectionKey {
        tunnel: member.tunnel(),
        catalog_digest: digest,
        scope_offer_id: match &offer {
            Offer::Workbench(proof) => proof.offer_id(),
            Offer::Legacy(proof) => proof.offer().offer,
        },
        selection_id: nonce,
    };
    let origin = member.origin().as_str();
    let call = |cmd| request_phone_shares(origin, addr, Duration::from_secs(3), key, point, cmd);
    match bounded(stop, call(PhoneShareCommand::Choose { selection })).await? {
        Ok(PhoneShareResponse::Selection { .. }) | Err(EnrollmentError::OutcomeUnknown) => {}
        _ => return None,
    }
    if matches!(&offer, Offer::Workbench(_)) {
        note_workbench_selection(member.tunnel(), digest);
    }
    let setup_end = Instant::now() + Duration::from_secs(10);
    let route = loop {
        if Instant::now() >= setup_end || now()? >= relay_expiry {
            return None;
        }
        match bounded(stop, call(PhoneShareCommand::GetSelection { selection })).await? {
            Ok(PhoneShareResponse::Ready { ready_envelope, .. }) => {
                let stamp = now()?;
                break match &offer {
                    Offer::Workbench(proof) => {
                        let ready = proof.verify_selection(nonce, &ready_envelope, stamp).ok()?;
                        management::VerifiedManagementRoute::from_workbench(ready, member.tunnel())
                            .ok()?
                    }
                    Offer::Legacy(proof) => {
                        proof.verify_selection(nonce, &ready_envelope, stamp).ok()?
                    }
                };
            }
            Ok(
                PhoneShareResponse::Selection { .. } | PhoneShareResponse::SelectionEmpty { .. },
            )
            | Err(EnrollmentError::OutcomeUnknown | EnrollmentError::Connection(_)) => {}
            _ => return None,
        }
        bounded(stop, tokio::time::sleep(Duration::from_millis(400))).await?;
    };
    let budget = setup_end
        .saturating_duration_since(Instant::now())
        .min(Duration::from_millis(relay_expiry.checked_sub(now()?)?));
    let socket = bounded(
        stop,
        transport::wss::connect_admitted_with_mode(
            origin,
            addr,
            budget,
            key,
            RelayMode::RendezvousV1,
            member.tunnel(),
        ),
    )
    .await?
    .ok()?;
    let idle = if matches!(&offer, Offer::Workbench(_)) {
        transport::MAX_IO_BUDGET
    } else {
        Duration::from_secs(5)
    };
    let (stream, mux) = transport::start_admitted(socket, member.tunnel(), idle).ok()?;
    let (cancel, token) = security::cancellation();
    let (done, finished) = tokio::sync::oneshot::channel();
    let display_stop = stop.clone();
    let call = async {
        let stream_stop = display_stop.clone();
        let mut next_offer = None;
        let result = management::invoke_with_workbench_handoff(
            security::Unbound::new(stream),
            identity,
            PeerPin::new(Role::Host, host),
            route,
            token,
            mode,
            |rows| async move {
                publish(phase, &display_stop, Phase::ManagementInventory(rows))?;
                selected.changed().await.ok()?;
                selected.borrow_and_update().clone()
            },
            |frame| publish(phase, &stream_stop, Phase::ManagementProjection(frame)).is_some(),
            &mut |offer| next_offer = Some(offer),
        )
        .await;
        let _ = done.send(());
        match result {
            Ok(ManagementOutcome::ControlPrepared) => next_offer.map(ManagementResult::Controller),
            Ok(outcome) => Some(ManagementResult::Outcome(outcome)),
            Err(ChannelError::OutcomeUnknown) => {
                Some(ManagementResult::Outcome(ManagementOutcome::Unknown))
            }
            Err(ChannelError::Unavailable | ChannelError::Denied) => None,
        }
    };
    let observe = async {
        if *stop.borrow() || stop.has_changed().is_err() {
            cancel.cancel();
            return;
        }
        tokio::select! { biased; _=stop.changed()=> cancel.cancel(), _=finished=>{} }
    };
    let (outcome, ()) = tokio::join!(call, observe);
    mux.request_close();
    if mux.wait_closed().await.is_err() {
        return Some(ManagementResult::Outcome(ManagementOutcome::Unknown));
    }
    outcome
}

/// Reads an independently signed list offer. A failed catalogue exchange
/// never falls through to a terminal session or grants input.
async fn fetch_published_catalogue(
    member: &RestoredMembership,
    key: &RelayAdmissionIdentity,
    point: &[u8; 65],
    addr: std::net::SocketAddr,
    offer: &VerifiedCatalogueOffer,
    relay_expiry: u64,
    identity: LocalIdentity,
    stop: &mut watch::Receiver<bool>,
) -> Option<Result<Vec<DisplayRow>, security::catalogue_read_channel::ReadError>> {
    let mut nonce = [0; 16];
    SystemRandom::new().fill(&mut nonce).ok()?;
    if nonce == [0; 16] || relay_expiry <= now()? {
        return None;
    }
    let exact = offer.selection(nonce);
    let selection = ShareSelectionKey {
        tunnel: exact.tunnel,
        catalog_digest: exact.catalog_digest,
        scope_offer_id: exact.offer,
        selection_id: exact.selection,
    };
    let origin = member.origin().as_str();
    let call = |cmd| request_phone_shares(origin, addr, Duration::from_secs(3), key, point, cmd);
    match bounded(stop, call(PhoneShareCommand::Choose { selection })).await? {
        Ok(PhoneShareResponse::Selection { .. }) | Err(EnrollmentError::OutcomeUnknown) => {}
        _ => return None,
    }
    let setup_end = Instant::now() + Duration::from_secs(10);
    let admitted = loop {
        if Instant::now() >= setup_end || now()? >= relay_expiry {
            return None;
        }
        match bounded(stop, call(PhoneShareCommand::GetSelection { selection })).await? {
            Ok(PhoneShareResponse::Ready { ready_envelope, .. }) => {
                break prepare_catalogue_read(member, offer, nonce, &ready_envelope, now()?)
                    .ok()?;
            }
            Ok(
                PhoneShareResponse::Selection { .. } | PhoneShareResponse::SelectionEmpty { .. },
            )
            | Err(EnrollmentError::OutcomeUnknown | EnrollmentError::Connection(_)) => {}
            _ => return None,
        }
        bounded(stop, tokio::time::sleep(Duration::from_millis(400))).await?;
    };
    let budget = setup_end
        .saturating_duration_since(Instant::now())
        .min(Duration::from_millis(relay_expiry.checked_sub(now()?)?));
    let socket = bounded(
        stop,
        transport::wss::connect_admitted_with_mode(
            origin,
            addr,
            budget,
            key,
            RelayMode::RendezvousV1,
            member.tunnel(),
        ),
    )
    .await?
    .ok()?;
    let fetch_time = now()?;
    let (stream, mux) = transport::start_admitted(
        socket,
        member.tunnel(),
        security::catalogue_read_channel::READ_TRANSPORT_IDLE_BUDGET,
    )
    .ok()?;
    let (cancel, token) = security::cancellation();
    let (done, finished) = tokio::sync::oneshot::channel();
    let read = async {
        let rows = admitted
            .fetch(
                security::Unbound::new(stream),
                identity,
                member.tunnel(),
                fetch_time,
                token,
                offer.mode(),
            )
            .await;
        let _ = done.send(());
        rows
    };
    let stop_and_join = async {
        if *stop.borrow() || stop.has_changed().is_err() {
            cancel.cancel();
            return;
        }
        tokio::select! {
            biased;
            _=stop.changed()=> cancel.cancel(),
            _=finished=>{},
        }
    };
    let (rows, ()) = tokio::join!(read, stop_and_join);
    mux.request_close();
    mux.wait_closed().await.ok()?;
    if *stop.borrow() || stop.has_changed().is_err() {
        None
    } else {
        Some(rows)
    }
}

enum WorkspaceProof {
    Legacy(crate::shares::PairedWorkspaceOffer),
    Workbench(security::workspace_rendezvous::VerifiedWorkbenchOffer),
}
enum WorkspaceReady {
    Legacy(crate::shares::SelectedWorkspaceRead),
    Workbench(
        security::PeerPin,
        security::workspace_rendezvous::VerifiedWorkbenchReady,
    ),
}
enum WorkspaceData {
    Projects(Vec<WorkspaceProjectRow>),
    Workbench(security::workbench_channel::Overview),
    Launch(security::workbench_launch::LaunchResult),
    History(security::workbench_history::TranscriptPage),
}
type SelectedWorkspaceOffer = (WorkspaceProof, [u8; 32], u64);

fn verified_workspace_offer(
    member: &RestoredMembership,
    response: &PhoneShareResponse,
    allow_legacy_projects: bool,
) -> Option<SelectedWorkspaceOffer> {
    let PhoneShareResponse::Shares {
        catalog_digest,
        catalog_envelope,
        expires_unix_ms,
        ..
    } = response
    else {
        return None;
    };
    let digest = lower_hex(catalog_digest).ok()?;
    let stamp = now()?;
    if let Ok(proof) =
        crate::shares::verify_workbench_offer_for(member, catalog_envelope, digest, stamp)
    {
        return Some((WorkspaceProof::Workbench(proof), digest, *expires_unix_ms));
    }
    if !allow_legacy_projects {
        return None;
    }
    let proof = verify_workspace_route_offer(member, catalog_envelope, digest, stamp).ok()?;
    Some((WorkspaceProof::Legacy(proof), digest, *expires_unix_ms))
}

/// A project/workbench selection is exact and read-only. Only an independently
/// verified full-device offer can return both views on the same connection.
#[allow(clippy::too_many_arguments)]
async fn fetch_published_workspace(
    member: &RestoredMembership,
    key: &RelayAdmissionIdentity,
    point: &[u8; 65],
    addr: std::net::SocketAddr,
    identity: LocalIdentity,
    stop: &mut watch::Receiver<bool>,
    mode: ListMode,
    verified: SelectedWorkspaceOffer,
    launch: Option<(&Mutex<Phase>, &mut watch::Receiver<Option<[u8; 16]>>)>,
    history: Option<security::workbench_history::HistoryRequest>,
) -> Option<Result<WorkspaceData, security::catalogue_read_channel::ReadError>> {
    let origin = member.origin().as_str();
    let call = |cmd| request_phone_shares(origin, addr, Duration::from_secs(3), key, point, cmd);
    let (offer, digest, relay_expiry) = verified;
    let mut nonce = [0; 16];
    SystemRandom::new().fill(&mut nonce).ok()?;
    if matches!(&offer, WorkspaceProof::Workbench(_)) {
        let intent = if history.is_some() {
            WorkbenchIntent::History
        } else if launch.is_some() {
            WorkbenchIntent::Launch
        } else {
            WorkbenchIntent::Overview
        };
        nonce = intent.bind(nonce);
    } else if launch.is_some() || history.is_some() {
        return None;
    }
    if nonce == [0; 16] || relay_expiry <= now()? {
        return None;
    }
    let selection = ShareSelectionKey {
        tunnel: member.tunnel(),
        catalog_digest: digest,
        scope_offer_id: match &offer {
            WorkspaceProof::Workbench(proof) => proof.offer_id(),
            WorkspaceProof::Legacy(proof) => proof.offer_id(),
        },
        selection_id: nonce,
    };
    match bounded(stop, call(PhoneShareCommand::Choose { selection })).await? {
        Ok(PhoneShareResponse::Selection { .. }) | Err(EnrollmentError::OutcomeUnknown) => {}
        _ => return None,
    }
    if matches!(&offer, WorkspaceProof::Workbench(_)) {
        note_workbench_selection(member.tunnel(), digest);
    }
    let setup_end = Instant::now() + Duration::from_secs(10);
    let signed_ready = loop {
        if Instant::now() >= setup_end || now()? >= relay_expiry {
            return None;
        }
        match bounded(stop, call(PhoneShareCommand::GetSelection { selection })).await? {
            Ok(PhoneShareResponse::Ready { ready_envelope, .. }) => break ready_envelope,
            Ok(
                PhoneShareResponse::Selection { .. } | PhoneShareResponse::SelectionEmpty { .. },
            )
            | Err(EnrollmentError::OutcomeUnknown | EnrollmentError::Connection(_)) => {}
            _ => return None,
        }
        bounded(stop, tokio::time::sleep(Duration::from_millis(400))).await?;
    };
    let admitted = match offer {
        WorkspaceProof::Legacy(proof) => {
            WorkspaceReady::Legacy(proof.select(member, nonce, &signed_ready, now()?).ok()?)
        }
        WorkspaceProof::Workbench(proof) => {
            let host = security::P256Spki::new(member.host_spki()).ok()?;
            let ready = proof.verify_selection(nonce, &signed_ready, now()?).ok()?;
            WorkspaceReady::Workbench(security::PeerPin::new(security::Role::Host, host), ready)
        }
    };
    let budget = setup_end
        .saturating_duration_since(Instant::now())
        .min(Duration::from_millis(relay_expiry.checked_sub(now()?)?));
    let socket = bounded(
        stop,
        transport::wss::connect_admitted_with_mode(
            origin,
            addr,
            budget,
            key,
            RelayMode::RendezvousV1,
            member.tunnel(),
        ),
    )
    .await?
    .ok()?;
    let idle = match &admitted {
        WorkspaceReady::Legacy(_) => security::catalogue_read_channel::READ_TRANSPORT_IDLE_BUDGET,
        WorkspaceReady::Workbench(_, _) if launch.is_some() || history.is_some() => {
            security::workbench_launch::IDLE_BUDGET
        }
        WorkspaceReady::Workbench(_, _) => security::workbench_channel::IDLE_BUDGET,
    };
    let (stream, mux) = transport::start_admitted(socket, member.tunnel(), idle).ok()?;
    let (cancel, token) = security::cancellation();
    let (done, finished) = tokio::sync::oneshot::channel();
    let display = stop.clone();
    let read = async {
        let io = security::Unbound::new(stream);
        let rows = match admitted {
            WorkspaceReady::Legacy(proof) => proof
                .fetch(io, identity, member.tunnel(), token)
                .await
                .map(WorkspaceData::Projects),
            WorkspaceReady::Workbench(pin, proof) if history.is_some() => {
                security::workbench_history::read(
                    io,
                    identity,
                    pin,
                    member.tunnel(),
                    proof,
                    history.expect("history intent checked"),
                    token,
                )
                .await
                .map(WorkspaceData::History)
            }
            WorkspaceReady::Workbench(pin, proof) if launch.is_some() => {
                let (phase, picked) = launch.expect("launch intent checked");
                security::workbench_launch::invoke(
                    io,
                    identity,
                    pin,
                    member.tunnel(),
                    proof,
                    token,
                    |choices| async move {
                        publish(phase, &display, Phase::LaunchChoices(choices))?;
                        picked.changed().await.ok()?;
                        *picked.borrow_and_update()
                    },
                )
                .await
                .map(WorkspaceData::Launch)
            }
            WorkspaceReady::Workbench(pin, proof) => security::workbench_channel::fetch_verified(
                io,
                identity,
                pin,
                member.tunnel(),
                proof,
                token,
                mode,
            )
            .await
            .map(WorkspaceData::Workbench),
        };
        let _ = done.send(());
        rows
    };
    let stop_and_join = async {
        if *stop.borrow() || stop.has_changed().is_err() {
            cancel.cancel();
            return;
        }
        tokio::select! {
            biased;
            _ = stop.changed() => cancel.cancel(),
            _ = finished => {},
        }
    };
    let (rows, ()) = tokio::join!(read, stop_and_join);
    mux.request_close();
    mux.wait_closed().await.ok()?;
    if *stop.borrow() || stop.has_changed().is_err() {
        return None;
    }
    Some(rows)
}

async fn select_prepared_controller(
    member: &RestoredMembership,
    key: &RelayAdmissionIdentity,
    point: &[u8; 65],
    address: std::net::SocketAddr,
    expected_offer: [u8; 16],
    stop: &mut watch::Receiver<bool>,
) -> Option<crate::shares::VerifiedShare> {
    let route = member.tunnel();
    let origin = member.origin().as_str();
    let call = |request| {
        request_phone_shares(origin, address, Duration::from_secs(3), key, point, request)
    };
    let end = Instant::now() + Duration::from_secs(18);
    let catalogue = loop {
        if Instant::now() >= end {
            return None;
        }
        match bounded(stop, call(PhoneShareCommand::GetShares { tunnel: route })).await? {
            Ok(PhoneShareResponse::Shares {
                catalog_digest,
                catalog_envelope,
                expires_unix_ms,
                ..
            }) => {
                let stamp = now()?;
                if expires_unix_ms > stamp {
                    if let Ok(digest) = lower_hex(&catalog_digest) {
                        if let Ok(catalogue) = crate::shares::verify_prepared_controller_catalogue(
                            member,
                            &catalog_envelope,
                            digest,
                            expected_offer,
                            stamp,
                        ) {
                            break catalogue;
                        }
                    }
                }
            }
            Ok(PhoneShareResponse::SharesEmpty { .. })
            | Err(EnrollmentError::OutcomeUnknown | EnrollmentError::Connection(_)) => {}
            _ => return None,
        }
        bounded(stop, tokio::time::sleep(Duration::from_millis(350))).await?;
    };
    let mut nonce = [0; 16];
    SystemRandom::new().fill(&mut nonce).ok()?;
    if nonce == [0; 16] {
        return None;
    }
    let selection = ShareSelectionKey {
        tunnel: route,
        catalog_digest: catalogue.digest(),
        scope_offer_id: expected_offer,
        selection_id: nonce,
    };
    match bounded(
        stop,
        call(PhoneShareCommand::Choose {
            selection: selection.clone(),
        }),
    )
    .await?
    {
        Ok(PhoneShareResponse::Selection { .. }) | Err(EnrollmentError::OutcomeUnknown) => {}
        _ => return None,
    }
    loop {
        let stamp = now()?;
        if Instant::now() >= end || stamp >= catalogue.expires_unix_ms() {
            return None;
        }
        match bounded(
            stop,
            call(PhoneShareCommand::GetSelection {
                selection: selection.clone(),
            }),
        )
        .await?
        {
            Ok(PhoneShareResponse::Ready { ready_envelope, .. }) => {
                return verify_ready(
                    member,
                    &catalogue,
                    expected_offer,
                    nonce,
                    &ready_envelope,
                    now()?,
                )
                .ok();
            }
            Ok(
                PhoneShareResponse::Selection { .. } | PhoneShareResponse::SelectionEmpty { .. },
            )
            | Err(EnrollmentError::OutcomeUnknown | EnrollmentError::Connection(_)) => {}
            _ => return None,
        }
        bounded(stop, tokio::time::sleep(Duration::from_millis(400))).await?;
    }
}

fn play_viewer(
    env: &jni::JNIEnv<'_>,
    facade: &GlobalRef,
    authority: crate::enrollment::DurablyAcceptedEnrollment,
    address: std::net::SocketAddr,
    runtime: &tokio::runtime::Runtime,
    phase: &Mutex<Phase>,
    stop: &mut watch::Receiver<bool>,
    dialogue: bool,
) -> Option<()> {
    let origin = Instant::now();
    let clock = Arc::new(move || {
        u64::try_from(origin.elapsed().as_millis()).map_err(|_| GrantError::Clock)
    });
    let viewer = {
        let mut phase = phase.lock().ok()?;
        if *stop.borrow() {
            return None;
        }
        let viewer = crate::start_android_observer_with_dialogue(
            env,
            facade.as_obj(),
            authority,
            address,
            ClientGrantState::new(clock),
            dialogue,
        )
        .ok()?;
        *phase = Phase::Viewing(viewer);
        viewer
    };
    runtime.block_on(async {
        while bounded(stop, tokio::time::sleep(Duration::from_millis(200)))
            .await
            .is_some()
        {
            if matches!(
                crate::status(viewer.token()),
                crate::ObserverStatus::Closed | crate::ObserverStatus::Unavailable
            ) {
                break;
            }
        }
    });
    cancel(viewer.token());
    None
}

fn notify_catalogue(env: &mut JNIEnv<'_>, facade: &GlobalRef, owner: i64) {
    // On failure the existing periodic poll still reads the same verified phase.
    if env
        .call_method(
            facade.as_obj(),
            "notifyCatalogueChanged",
            "(J)V",
            &[JValue::Long(owner)],
        )
        .is_err()
    {
        let _ = env.exception_clear();
    }
}

fn run(
    vm: JavaVM,
    facade: GlobalRef,
    input: Inputs,
    task: (i64, PhaseRef),
    mut stop: watch::Receiver<bool>,
    mut pick: watch::Receiver<Option<[u8; 16]>>,
    mut management_pick: watch::Receiver<
        Option<security::session_management_channel::ManagementRequest>,
    >,
) -> bool {
    let (owner, p) = task;
    let mut all_retired = true;
    let result = (|| -> Option<()> {
        let mut env = vm.attach_current_thread().ok()?;
        let data = AndroidDurableStore::new(&mut env, facade.as_obj()).load(input.local)?;
        let member = restore_membership(
            &data,
            input.origin.clone(),
            input.endpoint,
            input.relay,
            input.approval,
            now()?,
        )
        .ok()?;
        if *stop.borrow() {
            return None;
        }
        let url = url::Url::parse(member.origin().as_str()).ok()?;
        let addr = (url.host_str()?, url.port().unwrap_or(443))
            .to_socket_addrs()
            .ok()?
            .next()?;
        if *stop.borrow() {
            return None;
        }
        let endpoint = env.get_java_vm().ok()?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        let roles = open_roles(
            endpoint,
            facade.clone(),
            input.endpoint,
            input.origin,
            member.relay_id(),
        )
        .ok()?;
        let relay = roles.relay_for_enrollment(member.relay_id());
        let point: [u8; 65] = input.relay[26..].try_into().ok()?;
        let get = || {
            request_phone_shares(
                member.origin().as_str(),
                addr,
                Duration::from_secs(3),
                &relay,
                &point,
                PhoneShareCommand::GetShares {
                    tunnel: member.tunnel(),
                },
            )
        };
        let first = rt.block_on(bounded(&mut stop, async {
            if input.purpose != ReadPurpose::Projects || input.mode == ListMode::Sessions {
                crate::shares::await_ordinary_offer(|| async {
                    get().await.map(|reply| match now() {
                        Some(stamp) => fresh_workbench_offer(&member, reply, stamp),
                        None => reply,
                    })
                })
                .await
            } else {
                get().await
            }
        }));
        let workspace = (input.purpose != ReadPurpose::Management)
            .then(|| {
                first.as_ref()?.as_ref().ok().and_then(|response| {
                    verified_workspace_offer(
                        &member,
                        response,
                        input.purpose == ReadPurpose::Projects,
                    )
                })
            })
            .flatten();
        if let Some(workspace) = workspace {
            let (keys, provider) = roles.into_parts();
            let result = rt.block_on(fetch_published_workspace(
                &member,
                &relay,
                &point,
                addr,
                keys.endpoint,
                &mut stop,
                input.mode,
                workspace,
                (input.purpose == ReadPurpose::Launch).then_some((&*p, &mut pick)),
                match input.purpose {
                    ReadPurpose::History(request) => Some(request),
                    _ => None,
                },
            ));
            let control = if let Some(Ok(WorkspaceData::Launch(
                security::workbench_launch::LaunchResult::WithController(expected),
            ))) = result.as_ref()
            {
                rt.block_on(select_prepared_controller(
                    &member, &relay, &point, addr, *expected, &mut stop,
                ))
            } else {
                None
            };
            drop(relay);
            drop(keys.relay);
            drop(keys.approval);
            all_retired = provider.retire();
            if !all_retired {
                return None;
            }
            let phase = match result? {
                Ok(WorkspaceData::Workbench(view)) => Phase::Workbench(view),
                Ok(WorkspaceData::Projects(rows)) => Phase::Projects(rows),
                Ok(WorkspaceData::History(page)) => Phase::History(page),
                Ok(WorkspaceData::Launch(outcome)) => {
                    use security::{
                        session_management_channel::ManagementOutcome,
                        workbench_launch::LaunchResult,
                    };
                    match (outcome, control) {
                        (LaunchResult::WithController(_), Some(verified)) => {
                            let authority = member.authorize_share(verified, now()?).ok()?;
                            return play_viewer(
                                &env, &facade, authority, addr, &rt, &p, &mut stop, false,
                            );
                        }
                        (LaunchResult::Started | LaunchResult::WithController(_), _) => {
                            Phase::Management(ManagementOutcome::Applied)
                        }
                        (LaunchResult::Denied, _) => Phase::Management(ManagementOutcome::Denied),
                        (LaunchResult::Unknown, _) => Phase::Management(ManagementOutcome::Unknown),
                    }
                }
                Err(security::catalogue_read_channel::ReadError::Preparing) => {
                    Phase::CataloguePreparing
                }
                Err(_) => return None,
            };
            let notify = input.purpose == ReadPurpose::Shares
                && input.mode == ListMode::Sessions
                && matches!(phase, Phase::Workbench(_) | Phase::CataloguePreparing);
            publish(&p, &stop, phase)?;
            if notify {
                notify_catalogue(&mut env, &facade, owner);
            }
            return Some(());
        }
        if matches!(
            input.purpose,
            ReadPurpose::Projects | ReadPurpose::Launch | ReadPurpose::History(_)
        ) {
            return None;
        }
        if input.purpose == ReadPurpose::Management {
            // Never fall through to read-only or terminal consent on failure.
            let (keys, provider) = roles.into_parts();
            let result = match &first {
                Some(Ok(PhoneShareResponse::Shares {
                    catalog_digest,
                    catalog_envelope,
                    expires_unix_ms,
                    ..
                })) => lower_hex(catalog_digest).ok().and_then(|digest| {
                    publish(&p, &stop, Phase::Waiting)?;
                    rt.block_on(invoke_published_management(
                        &member,
                        &relay,
                        &point,
                        addr,
                        catalog_envelope,
                        digest,
                        *expires_unix_ms,
                        keys.endpoint,
                        input.mode,
                        &p,
                        &mut management_pick,
                        &mut stop,
                    ))
                }),
                _ => None,
            };
            let verified = match result {
                Some(ManagementResult::Controller(expected)) => rt.block_on(
                    select_prepared_controller(&member, &relay, &point, addr, expected, &mut stop),
                ),
                _ => None,
            };
            drop(relay);
            drop(keys.relay);
            drop(keys.approval);
            all_retired = provider.retire();
            if !all_retired || *stop.borrow() {
                return None;
            }
            match result? {
                ManagementResult::Outcome(result) => {
                    publish(&p, &stop, Phase::Management(result))?;
                    return Some(());
                }
                ManagementResult::Controller(_) => {
                    let authority = member.authorize_share(verified?, now()?).ok()?;
                    return play_viewer(&env, &facade, authority, addr, &rt, &p, &mut stop, true);
                }
            }
        }
        if let Some(Ok(PhoneShareResponse::Shares {
            catalog_digest,
            catalog_envelope,
            expires_unix_ms,
            ..
        })) = &first
        {
            let digest = lower_hex(catalog_digest).ok();
            if let Some(offer) = digest.and_then(|digest| {
                verify_catalogue_route_offer_for(
                    &member,
                    catalog_envelope,
                    digest,
                    now()?,
                    input.mode,
                )
                .ok()
            }) {
                let (keys, provider) = roles.into_parts();
                let rows = publish(&p, &stop, Phase::Loading).and_then(|()| {
                    rt.block_on(fetch_published_catalogue(
                        &member,
                        &relay,
                        &point,
                        addr,
                        &offer,
                        *expires_unix_ms,
                        keys.endpoint,
                        &mut stop,
                    ))
                });
                drop(relay);
                drop(keys.relay);
                drop(keys.approval);
                all_retired = provider.retire();
                if !all_retired {
                    return None;
                }
                let phase = match rows? {
                    Ok(rows) => Phase::Catalogue(rows),
                    Err(security::catalogue_read_channel::ReadError::Preparing) => {
                        Phase::CataloguePreparing
                    }
                    Err(_) => return None,
                };
                publish(&p, &stop, phase)?;
                if input.mode == ListMode::Sessions {
                    notify_catalogue(&mut env, &facade, owner);
                }
                return Some(());
            }
        }
        if input.mode == ListMode::Archived {
            let (keys, provider) = roles.into_parts();
            drop(relay);
            drop(keys);
            all_retired = provider.retire();
            return None;
        }
        // 中转暂时没有入口，不代表桌面返回了空会话列表。
        if matches!(&first, Some(Ok(PhoneShareResponse::SharesEmpty { .. }))) {
            drop(relay);
            let (keys, provider) = roles.into_parts();
            drop(keys);
            all_retired = provider.retire();
            if !all_retired {
                return None;
            }
            publish(&p, &stop, Phase::CataloguePreparing)?;
            notify_catalogue(&mut env, &facade, owner);
            return Some(());
        }
        let selection = rt.block_on(async {
            let origin = member.origin().as_str();
            let call = |cmd| {
                request_phone_shares(origin, addr, Duration::from_secs(3), &relay, &point, cmd)
            };
            let value = first?.ok()?;
            let (catalog_digest, catalog_envelope, relay_expiry) = match value {
                PhoneShareResponse::Shares {
                    catalog_digest,
                    catalog_envelope,
                    expires_unix_ms,
                    ..
                } => (catalog_digest, catalog_envelope, expires_unix_ms),
                _ => return None,
            };
            let catalog = verify_catalog(
                &member,
                &catalog_envelope,
                lower_hex(&catalog_digest).ok()?,
                now()?,
            )
            .ok()?;
            if relay_expiry <= now()? {
                return None;
            }
            publish(
                &p,
                &stop,
                Phase::Offers(
                    catalog
                        .offers()
                        .iter()
                        .map(|x| {
                            (
                                x.id(),
                                x.label().to_owned(),
                                if x.role() == cc_desk_remote_client::ClientRole::Controller {
                                    "controller"
                                } else {
                                    "observer"
                                },
                            )
                        })
                        .collect(),
                    catalog.expires_unix_ms(),
                ),
            )?;
            let remaining = Duration::from_millis(catalog.expires_unix_ms().checked_sub(now()?)?);
            let offer = bounded(
                &mut stop,
                tokio::time::timeout(remaining, async {
                    if let Some(x) = *pick.borrow_and_update() {
                        return Some(x);
                    }
                    pick.changed().await.ok()?;
                    *pick.borrow()
                }),
            )
            .await?
            .ok()??;
            if now()? >= catalog.expires_unix_ms() {
                return None;
            }
            let mut nonce = [0; 16];
            SystemRandom::new().fill(&mut nonce).ok()?;
            if nonce == [0; 16] {
                return None;
            }
            let key = ShareSelectionKey {
                tunnel: member.tunnel(),
                catalog_digest: catalog.digest(),
                scope_offer_id: offer,
                selection_id: nonce,
            };
            match bounded(
                &mut stop,
                call(PhoneShareCommand::Choose {
                    selection: key.clone(),
                }),
            )
            .await?
            {
                Ok(PhoneShareResponse::Selection { .. }) | Err(EnrollmentError::OutcomeUnknown) => {
                }
                _ => return None,
            }
            loop {
                if now()? >= catalog.expires_unix_ms() {
                    return None;
                }
                bounded(&mut stop, tokio::time::sleep(Duration::from_millis(750))).await?;
                match bounded(
                    &mut stop,
                    call(PhoneShareCommand::GetSelection {
                        selection: key.clone(),
                    }),
                )
                .await?
                {
                    Ok(PhoneShareResponse::Ready { ready_envelope, .. }) => {
                        let current = now()?;
                        let scope =
                            verify_ready(&member, &catalog, offer, nonce, &ready_envelope, current)
                                .ok()?;
                        return member.authorize_share(scope, current).ok();
                    }
                    Ok(
                        PhoneShareResponse::Selection { .. }
                        | PhoneShareResponse::SelectionEmpty { .. },
                    )
                    | Err(EnrollmentError::OutcomeUnknown | EnrollmentError::Connection(_)) => {}
                    _ => return None,
                }
            }
        });
        drop(relay);
        let (keys, provider) = roles.into_parts();
        drop(keys);
        all_retired = provider.retire();
        if !all_retired || *stop.borrow() {
            return None;
        }
        play_viewer(&env, &facade, selection?, addr, &rt, &p, &mut stop, false)
    })();
    if result.is_none() {
        if let Ok(mut state) = p.lock() {
            *state = if *stop.borrow() {
                Phase::Closed
            } else {
                Phase::Failed
            };
        }
    }
    all_retired
}
