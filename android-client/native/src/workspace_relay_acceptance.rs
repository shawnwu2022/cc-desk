use cc_desk_remote_transport::wss::{
    RelayAdmissionIdentity, RelayRole, RelaySigner, SignError, SigningRequest,
};
use std::{
    future::Future,
    pin::Pin,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

struct FixtureSigner {
    key: Arc<EcdsaKeyPair>,
    origin: String,
    id: [u8; 16],
    role: RelayRole,
}

impl RelaySigner for FixtureSigner {
    fn sign<'a>(
        &'a self,
        req: &'a SigningRequest,
    ) -> Pin<Box<dyn Future<Output = Result<[u8; 64], SignError>> + Send + 'a>> {
        Box::pin(async move {
            if req.origin() != self.origin || req.key_id() != self.id || req.role() != self.role {
                return Err(SignError);
            }
            let sig = self
                .key
                .sign(&SystemRandom::new(), req.transcript())
                .map_err(|_| SignError)?;
            sig.as_ref().try_into().map_err(|_| SignError)
        })
    }
}

fn relay_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
        .try_into()
        .unwrap()
}

fn relay_hex<const N: usize>(value: &Value) -> [u8; N] {
    let raw = value.as_str().unwrap();
    assert_eq!(raw.len(), 2 * N);
    std::array::from_fn(|i| u8::from_str_radix(&raw[2 * i..2 * i + 2], 16).unwrap())
}

struct RelayFixture(std::process::Child, std::path::PathBuf);
impl Drop for RelayFixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        for name in ["policy.json", "state.journal", "enrollment.journal"] {
            let _ = std::fs::remove_file(self.1.join(name));
        }
        let _ = std::fs::remove_dir(&self.1);
    }
}

#[tokio::test]
#[ignore = "requires the locally built Relay fixture with paired-share enrollment and fixture TLS"]
async fn read_signed_project_through_real_local_relay() {
    read_through_real_local_relay(false, false, false, false, false, None).await;
}

#[tokio::test]
#[ignore = "requires the locally built Relay fixture with paired-share enrollment and fixture TLS"]
async fn read_signed_workbench_through_real_local_relay() {
    read_through_real_local_relay(true, false, false, false, false, None).await;
}

#[tokio::test]
#[ignore = "requires the locally built Relay fixture with paired-share enrollment and fixture TLS"]
async fn manage_through_real_local_relay() {
    read_through_real_local_relay(true, true, false, false, false, None).await;
}

#[tokio::test]
#[ignore = "requires the locally built Relay fixture with paired-share enrollment and fixture TLS"]
async fn control_handoff_through_real_local_relay() {
    read_through_real_local_relay(true, true, true, false, false, None).await;
}

#[tokio::test]
#[ignore = "requires the locally built Relay fixture with paired-share enrollment and fixture TLS"]
async fn launch_choice_through_real_local_relay() {
    read_through_real_local_relay(true, false, false, true, false, None).await;
}

#[tokio::test]
#[ignore = "requires the isolated native relay fixture"]
async fn history_page_through_real_local_relay() {
    read_through_real_local_relay(true, false, false, false, false, Some(true)).await;
}

#[tokio::test]
#[ignore = "requires the isolated native relay fixture"]
async fn history_revoked_before_delivery_through_real_local_relay() {
    read_through_real_local_relay(true, false, false, false, false, Some(false)).await;
}

#[tokio::test]
#[ignore = "requires the isolated native relay fixture"]
async fn closed_resume_handoff_through_real_local_relay() {
    read_through_real_local_relay(true, true, true, false, true, None).await;
}

async fn read_through_real_local_relay(
    workbench: bool,
    manage: bool,
    control: bool,
    launch: bool,
    resume: bool,
    history: Option<bool>,
) {
    use cc_desk_remote_security::{
        Role, Unbound, cancellation,
        session_catalogue::{DisplayLifecycle, ListMode},
        session_management::{CurrentManagementScope, ManagementAction, ManagementGrant},
        session_management_channel::{
            self, ManagementOutcome, ManagementRequest, ManagementRow, VerifiedManagementRoute,
        },
        workbench_channel, workbench_history, workbench_launch,
        workspace_display::{WorkspaceProvider, project_display_rows},
        workspace_read_channel::{WorkspacePair, serve},
        workspace_rendezvous::{WorkbenchIntent, WorkspaceOffer, readiness_envelope},
    };
    use cc_desk_remote_transport::{
        start_admitted,
        wss::{
            RelayMode, test_only_connect_admitted_loopback_with_mode, test_only_enrollment_loopback,
        },
    };
    use std::{
        fs,
        future::ready,
        process::{Command, Stdio},
    };

    let fixture = std::path::PathBuf::from(
        std::env::var_os("CC_DESK_TEST_RELAY_ROOT").expect("local fixture root"),
    );
    let exe = std::path::PathBuf::from(
        std::env::var_os("CC_DESK_TEST_RELAY_EXE").expect("local fixture executable"),
    );
    let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reserve.local_addr().unwrap();
    let origin = format!("wss://foobar.com:{}/relay", address.port());
    let scratch = std::env::temp_dir().join(format!(
        "ccdesk-workspace-relay-{}-{}-{workbench}-{manage}-{control}-{launch}-{resume}-{history:?}",
        std::process::id(),
        relay_ms()
    ));
    fs::create_dir(&scratch).unwrap();
    let (host_relay, _, _, _) = test_identity(Role::Host);
    let (phone_relay, _, _, _) = test_identity(Role::Client);
    let host = [1u8; 16];
    let phone = [2u8; 16];
    let phone_point: [u8; 65] = phone_relay.public_key().as_ref().try_into().unwrap();
    let timestamp = relay_ms();
    fs::write(scratch.join("policy.json"),serde_json::to_vec(&json!({
        "schema":1,"policy_id":"TEST_ONLY_WORKSPACE","revision":1,
        "issued_at_unix_ms":timestamp,"not_before_unix_ms":timestamp - 1000,"expires_unix_ms":timestamp + 90_000,
        "listen":address.to_string(),"signed_wss_endpoint":origin,"browser_origins":[],
        "devices":[{"id":hex(&host),"public_key_sec1":hex(host_relay.public_key().as_ref()),"role":"Host"}],
        "routes":[],"enrollment_hosts":[hex(&host)]
    })).unwrap()).unwrap();
    fs::File::create_new(scratch.join("enrollment.journal")).unwrap();
    let command = || {
        let mut c = Command::new(&exe);
        c.arg("--policy")
            .arg(scratch.join("policy.json"))
            .arg("--tls-chain")
            .arg(fixture.join("tests/fixtures/chain.pem"))
            .arg("--tls-key")
            .arg(fixture.join("tests/fixtures/end.key"))
            .arg("--tls-ca")
            .arg(fixture.join("tests/fixtures/root.pem"))
            .arg("--enrollment-state")
            .arg(scratch.join("enrollment.journal"));
        c
    };
    assert!(
        command()
            .arg("--initialize-policy-state")
            .arg(scratch.join("state.journal"))
            .status()
            .unwrap()
            .success()
    );
    drop(reserve);
    let owned = RelayFixture(
        command()
            .arg("--watch-policy-state")
            .arg(scratch.join("state.journal"))
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
        scratch,
    );
    let host_relay = RelayAdmissionIdentity::new(
        host,
        RelayRole::Host,
        Arc::new(FixtureSigner {
            key: Arc::new(host_relay),
            origin: origin.clone(),
            id: host,
            role: RelayRole::Host,
        }),
    );
    let phone_relay = RelayAdmissionIdentity::new(
        phone,
        RelayRole::Phone,
        Arc::new(FixtureSigner {
            key: Arc::new(phone_relay),
            origin: origin.clone(),
            id: phone,
            role: RelayRole::Phone,
        }),
    );
    let budget = Duration::from_secs(3);
    let relay = |is_phone: bool, request: Value| {
        test_only_enrollment_loopback(
            &origin,
            address,
            budget,
            if is_phone { &phone_relay } else { &host_relay },
            is_phone.then_some(&phone_point),
            request,
        )
    };
    for attempt in 0..20 {
        if relay(false, json!({"op":"list"})).await.is_ok() {
            break;
        }
        assert!(attempt < 19, "the isolated Relay did not start");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let invite = relay(false, json!({"op":"create","ttl_seconds":60}))
        .await
        .unwrap();
    assert_eq!(invite["status"], "created");
    let binding = [6u8; 32];
    let claim = relay(
        true,
        json!({"op":"claim","code":invite["code"],"request_id":hex(&[3;16]),
        "endpoint_binding":hex(&binding),"candidate_attestation":"AQ"}),
    )
    .await
    .unwrap();
    assert_eq!(claim["status"], "pending");
    let approval = relay(
        false,
        json!({"op":"decide","invite_id":invite["invite_id"],
        "request_id":claim["request_id"],"approve":true,"native_approval":"Ag"}),
    )
    .await
    .unwrap();
    assert_eq!(approval["status"], "approved");
    let membership = relay(
        true,
        json!({"op":"status","request_id":claim["request_id"]}),
    )
    .await
    .unwrap();
    let tunnel = relay_hex::<16>(&membership["tunnel"]);
    let (signer, host_der, host_pin, host_identity) = test_identity(Role::Host);
    let (_, phone_der, phone_pin, phone_identity) = test_identity(Role::Client);
    let member =
        crate::enrollment::test_pinned_catalogue_membership_on_tunnel(host_der, phone_der, tunnel);
    let pair = WorkspacePair {
        host: host_pin.endpoint_id(),
        phone: phone_pin.endpoint_id(),
    };
    let offer = WorkspaceOffer {
        pair,
        membership_binding: binding,
        tunnel,
        offer: [3; 16],
    };
    let deadline = relay_ms() + 18_000;
    let sign = |bytes: &[u8]| {
        signer
            .sign(&SystemRandom::new(), bytes)
            .unwrap()
            .as_ref()
            .try_into()
            .unwrap()
    };
    let bytes = if workbench {
        offer.full_access_signing_bytes(deadline)
    } else {
        offer.signing_bytes(deadline)
    };
    let overview_offer = offer.envelope(deadline, sign(&bytes));
    let digest: [u8; 32] = digest::digest(&digest::SHA256, overview_offer.as_bytes())
        .as_ref()
        .try_into()
        .unwrap();
    let route = hex(&tunnel);
    let published = relay(
        false,
        json!({"op":"publish_shares","tunnel":route,"ttl_seconds":18,"catalog_envelope":overview_offer}),
    )
    .await
    .unwrap();
    assert_eq!(published["catalog_digest"], hex(&digest));
    let returned = relay(true, json!({"op":"get_shares","tunnel":route}))
        .await
        .unwrap();
    let wire = returned["catalog_envelope"].as_str().unwrap();
    let proof = verify_workspace_route_offer(&member, wire, digest, relay_ms());
    assert_eq!(proof.is_ok(), !workbench);
    assert!(verify_catalogue_route_offer(&member, wire, digest, relay_ms()).is_err());
    let nonce = if history.is_some() {
        WorkbenchIntent::History.bind([4; 16])
    } else if launch {
        WorkbenchIntent::Launch.bind([4; 16])
    } else if manage {
        WorkbenchIntent::Manage.bind([4; 16])
    } else {
        [4; 16]
    };
    let offer_id = hex(&offer.offer);
    let selection = hex(&nonce);
    let selected = relay(
        true,
        json!({"op":"choose_share","tunnel":route,"catalog_digest":hex(&digest),
        "scope_offer_id":offer_id,"selection_id":selection}),
    )
    .await
    .unwrap();
    assert_eq!(selected["status"], "share_selection");
    let observed = relay(false, json!({"op":"read_share_selection","tunnel":route}))
        .await
        .unwrap();
    assert_eq!(observed, selected);
    let ready_expiry = relay_ms() + 10_000;
    let ack = offer.select(digest, nonce);
    let ready_bytes = if workbench {
        ack.full_access_signing_bytes(ready_expiry)
    } else {
        ack.signing_bytes(ready_expiry)
    };
    let ready_wire = readiness_envelope(ready_expiry, sign(&ready_bytes));
    let answered = relay(
        false,
        json!({"op":"answer_share_selection","tunnel":route,"catalog_digest":hex(&digest),
        "scope_offer_id":offer_id,"selection_id":selection,"ready_envelope":ready_wire}),
    )
    .await
    .unwrap();
    assert_eq!(answered["status"], "share_selection_answered");
    let received = relay(true, json!({"op":"get_share_selection","tunnel":route}))
        .await
        .unwrap();
    let readiness = received["ready_envelope"].as_str().unwrap();
    let full_offer =
        || crate::shares::verify_workbench_offer_for(&member, wire, digest, relay_ms());
    assert_eq!(full_offer().is_ok(), workbench);

    let (h, p) = tokio::join!(
        test_only_connect_admitted_loopback_with_mode(
            &origin,
            address,
            budget,
            &host_relay,
            RelayMode::RendezvousV1,
            tunnel
        ),
        test_only_connect_admitted_loopback_with_mode(
            &origin,
            address,
            budget,
            &phone_relay,
            RelayMode::RendezvousV1,
            tunnel
        )
    );
    let (h, _ht) = start_admitted(h.unwrap(), tunnel, budget).unwrap();
    let (p, _pt) = start_admitted(p.unwrap(), tunnel, budget).unwrap();
    let projected = project_display_rows([("Demo lab", &[WorkspaceProvider::Codex][..])]).unwrap();
    let (_h, hc) = cancellation();
    let (_p, pc) = cancellation();
    let mut controller_offer = None;
    if let Some(keep) = history {
        use workbench_history::{HistoryMessage, HistoryRequest, TranscriptPage};
        let verified = || {
            full_offer()
                .unwrap()
                .verify_selection(nonce, readiness, relay_ms())
                .unwrap()
        };
        let wrong = WorkbenchIntent::Manage.bind(nonce);
        assert!(
            full_offer()
                .unwrap()
                .verify_selection(wrong, readiness, relay_ms())
                .is_err()
        );
        assert!(VerifiedManagementRoute::from_workbench(verified(), tunnel).is_err());
        let live = std::cell::Cell::new(true);
        let count = std::cell::Cell::new(0);
        let reference = [54; 32];
        let request = HistoryRequest {
            reference,
            offset: 32,
        };
        let expected = TranscriptPage {
            messages: vec![HistoryMessage {
                assistant: true,
                text: "fixture exact session second page".into(),
                truncated: false,
            }],
            has_more: true,
        };
        let (host, phone) = tokio::join!(
            workbench_history::serve(
                Unbound::new(h),
                host_identity,
                phone_pin,
                pair,
                budget,
                hc,
                || ready(live.get()),
                |chosen, stop, _| {
                    assert_eq!(chosen, request);
                    assert!(!stop.is_cancelled());
                    count.set(count.get() + 1);
                    live.set(keep);
                    ready(Ok(expected.clone()))
                },
            ),
            workbench_history::read(
                Unbound::new(p),
                phone_identity,
                host_pin,
                tunnel,
                verified(),
                request,
                pc
            ),
        );
        assert_eq!(count.get(), 1);
        if keep {
            assert_eq!(host, Ok(()));
            assert_eq!(phone, Ok(expected));
        } else {
            assert_eq!(
                host,
                Err(cc_desk_remote_security::catalogue_read_channel::ReadError::Denied)
            );
            assert!(phone.is_err());
        }
    } else if launch {
        let verified = || {
            full_offer()
                .unwrap()
                .verify_selection(nonce, readiness, relay_ms())
                .unwrap()
        };
        assert!(VerifiedManagementRoute::from_workbench(verified(), tunnel).is_err());
        let first = workbench_launch::LaunchChoice {
            reference: [21; 16],
            project: "Same project name".into(),
            provider: WorkspaceProvider::Codex,
            profile: "First profile".into(),
        };
        let exact = workbench_launch::LaunchChoice {
            reference: [22; 16],
            profile: "Second profile".into(),
            ..first.clone()
        };
        let starts = std::cell::Cell::new(0);
        let (host, phone) = tokio::join!(
            workbench_launch::serve(
                Unbound::new(h),
                host_identity,
                phone_pin,
                pair,
                Duration::from_secs(7),
                hc,
                || ready(true),
                || ready(Ok(vec![first.clone(), exact.clone()])),
                |chosen, stop, _| {
                    assert_eq!(chosen, exact.reference);
                    assert!(!stop.is_cancelled());
                    starts.set(starts.get() + 1);
                    ready(workbench_launch::LaunchResult::Started)
                },
            ),
            workbench_launch::invoke(
                Unbound::new(p),
                phone_identity,
                host_pin,
                tunnel,
                verified(),
                pc,
                |rows| {
                    assert_eq!(rows, vec![first.clone(), exact.clone()]);
                    ready(Some(rows[1].reference))
                },
            ),
        );
        assert_eq!(host, Ok(None));
        assert_eq!(phone, Ok(workbench_launch::LaunchResult::Started));
        assert_eq!(starts.get(), 1);
    } else if manage {
        let selected = || {
            full_offer()
                .unwrap()
                .verify_selection(nonce, readiness, relay_ms())
                .unwrap()
        };
        let host_route = VerifiedManagementRoute::from_workbench(selected(), tunnel).unwrap();
        let phone_route = VerifiedManagementRoute::from_workbench(selected(), tunnel).unwrap();
        assert!(VerifiedManagementRoute::from_workbench(selected(), [5; 16]).is_err());
        let row = ManagementRow {
            reference: [13; 32],
            title: "Original fixture title".into(),
            lifecycle: if resume {
                DisplayLifecycle::Closed
            } else {
                DisplayLifecycle::Open
            },
            archived: false,
        };
        let other = ManagementRow {
            reference: [14; 32],
            ..row.clone()
        };
        let scope = CurrentManagementScope {
            peer: pair.phone,
            membership: binding,
            document: [6; 32],
            project: [7; 32],
            source: [8; 32],
            profile_revision: 1,
            session: [9; 32],
            run: control.then_some([19; 32]),
        };
        let selected = if resume {
            ManagementAction::Resume
        } else if control {
            ManagementAction::Control
        } else {
            ManagementAction::Rename {
                title: "Updated fixture title".into(),
            }
        };
        let applied = std::cell::Cell::new(false);
        let host_ticket = std::cell::Cell::new(None);
        let mut client_ticket = None;
        let mut receive_ticket = |id| client_ticket = Some(id);
        let (host_result, phone_result) = tokio::join!(
            session_management_channel::serve_with_inventory(
                Unbound::new(h),
                host_identity,
                phone_pin,
                host_route,
                hc,
                |seen| ready(
                    seen.tunnel == tunnel
                        && seen.phone == pair.phone
                        && seen.membership_binding == binding
                ),
                |mode| {
                    assert_eq!(mode, ListMode::Sessions);
                    ready(Ok(vec![other.clone(), row.clone()]))
                },
                |r| {
                    assert_eq!(r.reference, row.reference);
                    assert_eq!(r.action, selected);
                    let grant = ManagementGrant::issue(scope, r.action, ()).unwrap();
                    ready(Some((grant.token(), grant)))
                },
                |mut grant, action, token, _, _| {
                    grant.redeem(Some(&scope), &token, &action).unwrap();
                    applied.set(true);
                    if control {
                        host_ticket.set(Some(session_management_channel::control_offer_id(token)));
                    }
                    ready(if control {
                        ManagementOutcome::ControlPrepared
                    } else {
                        ManagementOutcome::Applied
                    })
                },
            ),
            session_management_channel::invoke_with_workbench_handoff(
                Unbound::new(p),
                phone_identity,
                host_pin,
                phone_route,
                pc,
                ListMode::Sessions,
                |rows| {
                    assert_eq!(rows, vec![other.clone(), row.clone()]);
                    let exact = rows.iter().find(|r| r.reference == row.reference).unwrap();
                    ready(Some(ManagementRequest {
                        reference: exact.reference,
                        action: selected.clone(),
                    }))
                },
                |_| panic!("control handoff must not provide a read-only projection"),
                &mut receive_ticket,
            )
        );
        assert_eq!(host_result, Ok(()));
        assert_eq!(
            phone_result,
            Ok(if control {
                ManagementOutcome::ControlPrepared
            } else {
                ManagementOutcome::Applied
            })
        );
        assert!(applied.get());
        assert_eq!(host_ticket.get(), client_ticket);
        assert_eq!(client_ticket.is_some(), control);
        controller_offer = client_ticket;
    } else if workbench {
        let proof = full_offer().unwrap();
        assert!(
            proof
                .verify_selection([7; 16], readiness, relay_ms())
                .is_err()
        );
        let selected = proof
            .verify_selection(nonce, readiness, relay_ms())
            .unwrap();
        let expected = vec![workbench_channel::WorkbenchSession {
            reference: None,
            title: "Real relay fixture session".into(),
            lifecycle: DisplayLifecycle::Open,
            history_reference: None,
            provider: None,
            project_label: None,
            activity_ms: None,
        }];
        let (status, overview) = tokio::join!(
            workbench_channel::serve(
                Unbound::new(h),
                host_identity,
                phone_pin,
                pair,
                hc,
                |seen| ready(seen == pair),
                || ready(workbench_channel::PreparedProjects::encode(&projected)),
                |mode| {
                    assert_eq!(mode, ListMode::Sessions);
                    ready(Ok(expected.clone()))
                }
            ),
            workbench_channel::fetch_verified(
                Unbound::new(p),
                phone_identity,
                host_pin,
                tunnel,
                selected,
                pc,
                ListMode::Sessions
            )
        );
        assert_eq!(status, Ok(()));
        assert_eq!(
            overview,
            Ok(workbench_channel::Overview {
                projects: projected,
                sessions: expected
            })
        );
    } else {
        assert!(
            verify_workspace_route_offer(&member, wire, digest, relay_ms())
                .unwrap()
                .select(&member, [7; 16], readiness, relay_ms())
                .is_err()
        );
        let selected = proof
            .unwrap()
            .select(&member, nonce, readiness, relay_ms())
            .unwrap();
        let (status, rows) = tokio::join!(
            serve(
                Unbound::new(h),
                host_identity,
                phone_pin,
                pair,
                hc,
                |seen| ready(seen == pair),
                || ready(Ok(projected.clone()))
            ),
            selected.fetch(Unbound::new(p), phone_identity, tunnel, pc)
        );
        assert_eq!(status, Ok(()));
        assert_eq!(rows, Ok(projected));
    }
    drop((_ht, _pt));
    let cleared = relay(
        false,
        json!({"op":"clear_shares","tunnel":route,"catalog_digest":hex(&digest)}),
    )
    .await
    .unwrap();
    assert_eq!(cleared["status"], "shares_cleared");
    let empty = relay(true, json!({"op":"get_shares","tunnel":route}))
        .await
        .unwrap();
    assert_eq!(empty["status"], "shares_empty");

    if let Some(expected_offer) = controller_offer {
        fn path_hex(bytes: &[u8]) -> String {
            hex(bytes)
        }
        let second_deadline = relay_ms() + 15_000;
        let share = |id: [u8; 16], role: &str| {
            envelope(
                &signer,
                CATALOG_DOMAIN,
                json!({
                    "version":1, "relayOrigin":member.origin().as_str(), "tunnel":route,
                    "endpointBinding":path_hex(&binding), "catalogId":path_hex(&[33;16]),
                    "expiresUnixMs":second_deadline.to_string(),
                    "offers":[{
                        "offerId":path_hex(&id), "role":role, "session":"71".repeat(16),
                        "run":"test-original-run", "generation":"7", "label":"Fixture"
                    }]
                }),
            )
        };
        for (id, role) in [([71; 16], "Controller"), (expected_offer, "Observer")] {
            let wrong = share(id, role);
            let digest = digest::digest(&digest::SHA256, wrong.as_bytes())
                .as_ref()
                .try_into()
                .unwrap();
            assert!(
                verify_prepared_controller_catalogue(
                    &member,
                    &wrong,
                    digest,
                    expected_offer,
                    relay_ms()
                )
                .is_err()
            );
        }
        let wire = share(expected_offer, "Controller");
        let digest: [u8; 32] = digest::digest(&digest::SHA256, wire.as_bytes())
            .as_ref()
            .try_into()
            .unwrap();
        let published = relay(
            false,
            json!({"op":"publish_shares","tunnel":route,
            "ttl_seconds":15,"catalog_envelope":wire}),
        )
        .await
        .unwrap();
        assert_eq!(published["catalog_digest"], hex(&digest));
        let response = relay(true, json!({"op":"get_shares","tunnel":route}))
            .await
            .unwrap();
        let signed = response["catalog_envelope"].as_str().unwrap();
        let catalogue = verify_prepared_controller_catalogue(
            &member,
            signed,
            digest,
            expected_offer,
            relay_ms(),
        )
        .unwrap();
        let controller_nonce = [39; 16];
        let fields = || {
            json!({"tunnel":route, "catalog_digest":hex(&digest),
            "scope_offer_id":hex(&expected_offer), "selection_id":hex(&controller_nonce)})
        };
        let mut choose = fields();
        choose["op"] = Value::from("choose_share");
        assert_eq!(
            relay(true, choose).await.unwrap()["status"],
            "share_selection"
        );
        let signed_ready = envelope(
            &signer,
            READY_DOMAIN,
            json!({
                "version":1, "relayOrigin":member.origin().as_str(), "tunnel":route,
                "endpointBinding":hex(&binding), "catalogDigest":hex(&digest),
                "offerId":hex(&expected_offer), "selectionId":hex(&controller_nonce),
                "session":"71".repeat(16), "run":"test-original-run", "generation":"7",
                "role":"Controller", "expiresUnixMs":second_deadline.to_string()
            }),
        );
        let mut answer = fields();
        answer["op"] = Value::from("answer_share_selection");
        answer["ready_envelope"] = Value::from(signed_ready);
        assert_eq!(
            relay(false, answer).await.unwrap()["status"],
            "share_selection_answered"
        );
        let received = relay(true, json!({"op":"get_share_selection","tunnel":route}))
            .await
            .unwrap();
        let ready = received["ready_envelope"].as_str().unwrap();
        let original = verify_ready(
            &member,
            &catalogue,
            expected_offer,
            controller_nonce,
            ready,
            relay_ms(),
        )
        .unwrap();
        assert_eq!(original.role, DataRole::Controller);
        assert_eq!(original.scope.run, "test-original-run");
        let auth = member.authorize_share(original, relay_ms()).unwrap();
        assert_eq!(auth.scope().unwrap().run, "test-original-run");
        let clear = relay(
            false,
            json!({"op":"clear_shares","tunnel":route,"catalog_digest":hex(&digest)}),
        )
        .await
        .unwrap();
        assert_eq!(clear["status"], "shares_cleared");
    }
    let revoked = relay(false, json!({"op":"revoke","tunnel":route}))
        .await
        .unwrap();
    assert_eq!(revoked["status"], "revoked");
    let denied = relay(true, json!({"op":"get_shares","tunnel":route}))
        .await
        .unwrap();
    assert_eq!(denied["status"], "rejected");
    drop(owned);
}
