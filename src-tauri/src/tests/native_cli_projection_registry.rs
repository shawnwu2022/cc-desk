use super::*;
use crate::cli::native_projection::wire::{ProjectionState, ResourceItem, ResourceKind};
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
fn n(x: u64) -> WireU64 {
    WireU64::parse(&x.to_string()).unwrap()
}
fn owner() -> Owner {
    Owner {
        instance: "instance".into(),
        window: "main".into(),
        epoch: n(1),
    }
}
fn grant(path: &std::path::Path, title: &str, live: Arc<AtomicBool>) -> Grant {
    fs::create_dir_all(path.join("projects/p")).unwrap();
    fs::write(
        path.join("projects/p/same.jsonl"),
        format!("{{\"type\":\"custom-title\",\"customTitle\":\"{title}\"}}\n"),
    )
    .unwrap();
    Grant {
        owner: owner(),
        cli: CliKind::Claude,
        profile_id: "p".into(),
        profile_revision: n(1),
        target: ScopeTarget::Profile {
            profile_id: "p".into(),
            expected_profile_revision: n(1),
            project_ids: vec![],
        },
        basis: SourceBasis::ConfiguredProfile,
        root: Root::open(path).unwrap(),
        projects: vec![],
        user_config: None,
        check: Arc::new(move || {
            if live.load(Ordering::SeqCst) {
                Ok(())
            } else {
                Err("SCOPE_REVOKED")
            }
        }),
    }
}
fn request(source: SourceRef) -> ReadRequest {
    ReadRequest {
        source,
        resource_kind: ResourceKind::History,
        request_epoch: n(9),
        query: None,
        session_id: None,
        limit: 100,
        offset: 0,
    }
}

#[test]
#[allow(non_snake_case)]
fn NativeArchive_DisplayedLocatorAvoidsRescanButRechecksTarget_074() {
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let live = Arc::new(AtomicBool::new(true));
    let checks = Arc::new(AtomicUsize::new(0));
    let mut g = grant(root.path(), "unused", live.clone());
    g.cli = CliKind::Codex;
    g.projects = vec![AdmittedProject {
        id: "project".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
        *project_ids = vec!["project".into()];
    }
    let count = checks.clone();
    let valid = live.clone();
    g.check = Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
        if valid.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err("SCOPE_REVOKED")
        }
    });
    fs::create_dir_all(root.path().join("sessions")).unwrap();
    let id = "00000000-0000-4000-8000-000000000000";
    for index in 0..128 {
        let id = format!("00000000-0000-4000-8000-{index:012}");
        fs::write(root.path().join(format!("sessions/{id}.jsonl")), format!("{}\n{}\n",
            serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":project.path(),"source":"cli"}}),
            serde_json::json!({"type":"event_msg","payload":{"type":"user_message","message":"fixture"}}))).unwrap();
    }
    let registry = ScopeRegistry::new(4);
    let source = registry.register(g).unwrap();
    let key = serde_json::json!(["local", "codex", source.source_root_key, id]).to_string();
    registry.read(&owner(), &request(source.clone())).unwrap();
    checks.store(0, Ordering::SeqCst);
    let started = std::time::Instant::now();
    registry.authorize_rename(&owner(), &source, &key).unwrap();
    let scan_ms = started.elapsed().as_secs_f64() * 1000.0;
    let scan_checks = checks.swap(0, Ordering::SeqCst);
    let started = std::time::Instant::now();
    let authority = registry.locate_archive(&owner(), &source, &key).unwrap();
    let locate_ms = started.elapsed().as_secs_f64() * 1000.0;
    let locate_checks = checks.load(Ordering::SeqCst);
    println!("ARCHIVE_LOCATOR_PERF scan_ms={scan_ms:.3} locate_ms={locate_ms:.3} scan_checks={scan_checks} locate_checks={locate_checks}");
    assert!(
        scan_checks > locate_checks,
        "full observation performs extra checks"
    );
    assert!(
        locate_checks <= 4,
        "locator must not scan unrelated history"
    );
    let path = root.path().join(format!("sessions/{id}.jsonl"));
    let thread = serde_json::json!({"id":id,"cwd":project.path(),"path":path});
    authority.check_thread(&thread).unwrap();
    fs::write(
        &path,
        format!(
            "{}\n",
            serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":root.path()}})
        ),
    )
    .unwrap();
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SESSION_ORIGIN_AMBIGUOUS"
    );
    let mut foreign = owner();
    foreign.epoch = n(7);
    assert!(registry.locate_archive(&foreign, &source, &key).is_err());
    let mut stale = source.clone();
    stale.profile_revision = n(9);
    assert!(registry.locate_archive(&owner(), &stale, &key).is_err());
    live.store(false, Ordering::SeqCst);
    assert!(registry.locate_archive(&owner(), &source, &key).is_err());
}

#[test]
#[allow(non_snake_case)]
fn Opencode_RenameAuthorityRequiresExactScopedDatabaseSession_040() {
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(root.path().join("custom.db")).unwrap();
    db.execute_batch(include_str!("fixtures/opencode-schema-1.19.0.sql"))
        .unwrap();
    db.execute("INSERT INTO project (id,worktree,time_created,time_updated,sandboxes) VALUES ('p',?1,1,1,'[]')", [project.path().to_str().unwrap()]).unwrap();
    db.execute("INSERT INTO session (id,project_id,slug,directory,title,version,cost,tokens_input,tokens_output,tokens_reasoning,tokens_cache_read,tokens_cache_write,time_created,time_updated) VALUES ('ses_fixture','p','fixture',?1,'Old','1.19.0',0,0,0,0,0,0,1,1)", [project.path().to_str().unwrap()]).unwrap();
    drop(db);
    let live = Arc::new(AtomicBool::new(true));
    let mut g = grant(root.path(), "unused", live.clone());
    g.cli = CliKind::Opencode;
    g.root = Root::open_sqlite(root.path(), "custom.db").unwrap();
    g.projects = vec![AdmittedProject {
        id: "p".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
        *project_ids = vec!["p".into()];
    }
    let registry = ScopeRegistry::new(8);
    let source = registry.register(g).unwrap();
    let key = serde_json::to_string(&serde_json::json!([
        "local",
        "opencode",
        source.source_root_key,
        "ses_fixture"
    ]))
    .unwrap();
    let authority = registry.authorize_rename(&owner(), &source, &key).unwrap();
    assert_eq!(authority.native_id, "ses_fixture");
    live.store(false, Ordering::SeqCst);
    assert!(authority.current().is_err());
    assert!(registry.authorize_rename(&owner(), &source, &key).is_err());
}

#[test]
#[allow(non_snake_case)]
fn NativeRename_AuthorityRequiresCurrentExactOwnerAndPositiveProject_006() {
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let live = Arc::new(AtomicBool::new(true));
    let registry = ScopeRegistry::new(8);
    let mut g = grant(root.path(), "unused", live.clone());
    g.cli = CliKind::Codex;
    g.projects = vec![AdmittedProject {
        id: "project".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
        *project_ids = vec!["project".into()];
    }
    fs::create_dir_all(root.path().join("sessions")).unwrap();
    let path = root.path().join("sessions/rollout.jsonl");
    let id = "00000000-0000-4000-8000-000000000001";
    fs::write(&path,format!("{}\n{}\n",serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":project.path(),"source":"cli"}}),serde_json::json!({"type":"event_msg","payload":{"type":"user_message","message":"task"}}))).unwrap();
    let source = registry.register(g).unwrap();
    let key = serde_json::to_string(&serde_json::json!([
        "local",
        "codex",
        source.source_root_key,
        id
    ]))
    .unwrap();
    let mut foreign = owner();
    foreign.epoch = n(2);
    assert_eq!(
        registry
            .authorize_rename(&foreign, &source, &key)
            .err()
            .unwrap()
            .code,
        "FORBIDDEN"
    );
    let mut stale = source.clone();
    stale.identity_epoch = n(9);
    assert_eq!(
        registry
            .authorize_rename(&owner(), &stale, &key)
            .err()
            .unwrap()
            .code,
        "SCOPE_STALE"
    );
    assert_eq!(
        registry
            .authorize_rename(&owner(), &source, "unobserved")
            .err()
            .unwrap()
            .code,
        "SESSION_NOT_FOUND"
    );
    let authority = registry.authorize_rename(&owner(), &source, &key).unwrap();
    let thread = serde_json::json!({"id":id,"cwd":project.path(),"path":path});
    authority.check_thread(&thread).unwrap();
    let mut wrong = thread.clone();
    wrong["cwd"] = serde_json::json!(root.path());
    assert_eq!(
        authority.check_thread(&wrong).unwrap_err().code,
        "SESSION_ORIGIN_AMBIGUOUS"
    );
    let mut wrong = thread.clone();
    wrong["path"] = serde_json::json!(project.path().join("foreign.jsonl"));
    assert!(authority.check_thread(&wrong).is_err());
    live.store(false, Ordering::SeqCst);
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SCOPE_REVOKED"
    );
    live.store(true, Ordering::SeqCst);
    authority.current().unwrap();
    let mut expanded = grant(root.path(), "unused", live.clone());
    expanded.cli = CliKind::Codex;
    expanded.target = ScopeTarget::Profile {
        profile_id: "p".into(),
        expected_profile_revision: n(1),
        project_ids: vec!["project".into(), "other".into()],
    };
    expanded.projects = ["project", "other"]
        .iter()
        .map(|id| AdmittedProject {
            id: (*id).into(),
            root: Root::open(project.path()).unwrap(),
            paths: vec![project.path().to_owned()],
        })
        .collect();
    registry.register(expanded).unwrap();
    assert!(live.load(Ordering::SeqCst));
    assert_eq!(authority.current().unwrap_err().code, "SCOPE_REVOKED");
}

#[test]
#[allow(non_snake_case)]
fn NativeRename_CodexCompressedLogicalPathRetainsAuthority_046() {
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let live = Arc::new(AtomicBool::new(true));
    let registry = ScopeRegistry::new(4);
    let mut g = grant(root.path(), "unused", live.clone());
    g.cli = CliKind::Codex;
    g.projects = vec![AdmittedProject {
        id: "project".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
        *project_ids = vec!["project".into()];
    }
    fs::create_dir(root.path().join("sessions")).unwrap();
    let path = root.path().join("sessions/rollout.jsonl");
    let compressed = path.with_extension("jsonl.zst");
    let id = "00000000-0000-4000-8000-000000000046";
    let metadata = serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":project.path(),"source":"cli"}});
    let bytes = format!("{metadata}\n");
    let encoded = zstd::stream::encode_all(bytes.as_bytes(), 1).unwrap();
    fs::write(&compressed, &encoded).unwrap();
    let source = registry.register(g).unwrap();
    let key = serde_json::to_string(&serde_json::json!([
        "local",
        "codex",
        source.source_root_key,
        id
    ]))
    .unwrap();
    let authority = registry.authorize_rename(&owner(), &source, &key).unwrap();
    let thread = serde_json::json!({"id":id,"cwd":project.path(),"path":path});

    authority.check_thread(&thread).unwrap();
    // 重命名的兼容回退不能扩大永久删除准入。
    assert_eq!(
        authority.check_delete_thread(&thread).unwrap_err().code,
        "SESSION_NOT_FOUND"
    );
    let mut wrong = thread.clone();
    wrong["path"] = serde_json::json!(project.path().join("sessions/rollout.jsonl"));
    assert!(authority.check_thread(&wrong).is_err());
    wrong = thread.clone();
    wrong["path"] = serde_json::json!(root.path().join("sessions/rollout.log"));
    fs::write(root.path().join("sessions/rollout.log.zst"), &encoded).unwrap();
    assert_eq!(
        authority.check_thread(&wrong).unwrap_err().code,
        "SESSION_NOT_FOUND"
    );

    // 明文存在时保持优先，即使内容无效也不能改读压缩副本。
    fs::write(&path, b"{}\n").unwrap();
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SESSION_ORIGIN_AMBIGUOUS"
    );
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SOURCE_NOT_REGULAR"
    );
    fs::remove_dir(&path).unwrap();

    let mut wrong_meta = metadata.clone();
    wrong_meta["payload"]["id"] = serde_json::json!("00000000-0000-4000-8000-000000000047");
    fs::write(
        &compressed,
        zstd::stream::encode_all(format!("{wrong_meta}\n").as_bytes(), 1).unwrap(),
    )
    .unwrap();
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SESSION_ORIGIN_AMBIGUOUS"
    );
    wrong_meta = metadata;
    wrong_meta["payload"]["cwd"] = serde_json::json!(root.path());
    fs::write(
        &compressed,
        zstd::stream::encode_all(format!("{wrong_meta}\n").as_bytes(), 1).unwrap(),
    )
    .unwrap();
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SESSION_ORIGIN_AMBIGUOUS"
    );
    fs::write(&compressed, b"not zstd").unwrap();
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SOURCE_INVALID"
    );
    let oversized = format!(
        "{}\n{bytes}",
        "x".repeat(super::super::scoped_fs::Limits::default().file_bytes + 1)
    );
    fs::write(
        &compressed,
        zstd::stream::encode_all(oversized.as_bytes(), 1).unwrap(),
    )
    .unwrap();
    assert!(authority.check_thread(&thread).is_err());
    fs::remove_file(&compressed).unwrap();
    fs::create_dir(&compressed).unwrap();
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SOURCE_NOT_REGULAR"
    );
    fs::remove_dir(&compressed).unwrap();
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SESSION_NOT_FOUND"
    );
    fs::write(&compressed, &encoded).unwrap();
    live.store(false, Ordering::SeqCst);
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SCOPE_REVOKED"
    );
}

#[test]
#[allow(non_snake_case)]
fn NativeRename_UnregisteredProjectAndRunScopesNeverAuthorize_007() {
    let temp = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(8);
    let source = registry
        .register(grant(
            temp.path(),
            "unused",
            Arc::new(AtomicBool::new(true)),
        ))
        .unwrap();
    assert_eq!(
        registry
            .authorize_rename(&owner(), &source, "x")
            .err()
            .unwrap()
            .code,
        "FORBIDDEN"
    );
    let mut g = grant(temp.path(), "unused", Arc::new(AtomicBool::new(true)));
    g.target = ScopeTarget::Run {
        run_id: "run".into(),
        generation: 1,
    };
    let source = registry.register(g).unwrap();
    assert_eq!(
        registry
            .authorize_rename(&owner(), &source, "x")
            .err()
            .unwrap()
            .code,
        "SESSION_IDENTITY_UNKNOWN"
    );
}

#[test]
#[allow(non_snake_case)]
fn NativeRename_OperationIdentityNeverReplaysUnknown_008() {
    use crate::cli::native_rename::{Operations, RenameRequest};
    let temp = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(8);
    let source = registry
        .register(grant(
            temp.path(),
            "unused",
            Arc::new(AtomicBool::new(true)),
        ))
        .unwrap();
    let caller = crate::cli::snapshot::CallerIdentity {
        instance_id: "instance".into(),
        window_label: "main".into(),
        webview_epoch: n(1),
    };
    let request = RenameRequest {
        operation_id: "operation".into(),
        source,
        session_key: "key".into(),
        title: "new".into(),
    };
    request.validate().unwrap();
    let operations = Operations::default();
    assert!(operations.begin(&caller, &request).unwrap().is_none());
    assert_eq!(
        operations
            .begin(&caller, &request)
            .unwrap()
            .unwrap()
            .unwrap_err()
            .code,
        "RENAME_OUTCOME_UNKNOWN"
    );
    let mut changed = request.clone();
    changed.title = "different".into();
    assert_eq!(
        operations.begin(&caller, &changed).unwrap_err().code,
        "RENAME_OPERATION_CONFLICT"
    );
    operations.finish(&caller, &request, Err(safe("RENAME_OUTCOME_UNKNOWN")));
    assert_eq!(
        operations
            .begin(&caller, &request)
            .unwrap()
            .unwrap()
            .unwrap_err()
            .code,
        "RENAME_OUTCOME_UNKNOWN"
    );
    let mut invalid = request.clone();
    invalid.title = "\nsecret".into();
    assert!(invalid.validate().is_err());
}

#[test]
#[allow(non_snake_case)]
fn NativeRename_ReclamationPinsInflightAndFullLiveCallers_018() {
    use crate::cli::native_rename::{Operations, RenameRequest};
    let temp = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(8);
    let source = registry
        .register(grant(
            temp.path(),
            "unused",
            Arc::new(AtomicBool::new(true)),
        ))
        .unwrap();
    let caller = crate::cli::snapshot::CallerIdentity {
        instance_id: "instance".into(),
        window_label: "main".into(),
        webview_epoch: n(1),
    };
    let mut other_instance = caller.clone();
    other_instance.instance_id = "other-instance".into();
    let mut other_window = caller.clone();
    other_window.window_label = "other-window".into();
    let mut other_epoch = caller.clone();
    other_epoch.webview_epoch = n(2);
    let mut request = RenameRequest {
        operation_id: "operation".into(),
        source,
        session_key: "key".into(),
        title: "new".into(),
    };
    let operations = Operations::default();
    // 旧文档的在途操作填满预算，失权本身不能释放它们。
    for index in 0..4096 {
        request.operation_id = format!("pending-{index}");
        assert!(operations.begin(&other_epoch, &request).unwrap().is_none());
    }
    operations
        .release_revoked(|owner| owner == &caller)
        .unwrap();
    assert_eq!(
        operations.begin(&caller, &request).unwrap_err().code,
        "SOURCE_BUSY"
    );
    operations.finish(&other_epoch, &request, Err(safe("RENAME_OUTCOME_UNKNOWN")));
    operations
        .release_revoked(|owner| owner == &caller)
        .unwrap();
    assert!(operations.begin(&caller, &request).unwrap().is_none());
    operations.finish(&caller, &request, Err(safe("RENAME_OUTCOME_UNKNOWN")));
    operations
        .release_revoked(|owner| owner == &caller)
        .unwrap();
    assert_eq!(
        operations
            .begin(&caller, &request)
            .unwrap()
            .unwrap()
            .unwrap_err()
            .code,
        "RENAME_OUTCOME_UNKNOWN"
    );
    let mut conflict = request.clone();
    conflict.title = "different".into();
    assert_eq!(
        operations.begin(&caller, &conflict).unwrap_err().code,
        "RENAME_OPERATION_CONFLICT"
    );
    request.operation_id = "pending-0".into();
    assert_eq!(
        operations
            .begin(&other_epoch, &request)
            .unwrap()
            .unwrap()
            .unwrap_err()
            .code,
        "RENAME_OUTCOME_UNKNOWN"
    );
    let operations = Operations::default();
    for owner in [&caller, &other_instance, &other_window, &other_epoch] {
        assert!(operations.begin(owner, &request).unwrap().is_none());
        operations.finish(owner, &request, Err(safe("RENAME_OUTCOME_UNKNOWN")));
    }
    // 多个仍有授权的完整 caller 均保留；同 instance 或 epoch 本身不是授权。
    operations
        .release_revoked(|owner| owner == &caller || owner == &other_instance)
        .unwrap();
    for owner in [&caller, &other_instance] {
        assert_eq!(
            operations
                .begin(owner, &request)
                .unwrap()
                .unwrap()
                .unwrap_err()
                .code,
            "RENAME_OUTCOME_UNKNOWN"
        );
    }
    for owner in [&other_window, &other_epoch] {
        assert!(operations.begin(owner, &request).unwrap().is_none());
    }
}

#[test]
#[allow(non_snake_case)]
fn NativeRename_ClaudeValidPlainScopePinsExactTranscript_011() {
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let mut g = grant(root.path(), "unused", Arc::new(AtomicBool::new(true)));
    fs::remove_file(root.path().join("projects/p/same.jsonl")).unwrap();
    let id = "00000000-0000-4000-8000-000000000011";
    fs::write(root.path().join(format!("projects/p/{id}.jsonl")),format!("{}\n",serde_json::json!({"type":"user","sessionId":id,"cwd":project.path(),"message":{"content":"fixture"}}))).unwrap();
    g.projects = vec![AdmittedProject {
        id: "project".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
        *project_ids = vec!["project".into()];
    }
    let source = registry.register(g).unwrap();
    let key = serde_json::to_string(&serde_json::json!([
        "local",
        "claude",
        source.source_root_key,
        id
    ]))
    .unwrap();
    let authority = registry.authorize_rename(&owner(), &source, &key).unwrap();
    assert_eq!(authority.native_id, id);
    authority.verify_claude(None).unwrap();
    let private = authority.prepare_claude().unwrap();
    let bridge = private
        .install_bridge(crate::cli::native_rename::claude::embedded_bridge())
        .unwrap();
    let environment = std::env::vars_os().collect();
    let mut child =
        crate::cli::native_rename::claude::command(&environment, &bridge, &private.path)
            .unwrap()
            .spawn()
            .unwrap();
    let result = crate::cli::native_rename::claude::process(
        &mut child,
        &authority,
        "SDK native title",
        &|| Ok(()),
    );
    let _ = child.kill();
    let _ = child.wait();
    result.unwrap();
    authority.verify_claude(Some("SDK native title")).unwrap();
    let data = fs::read_to_string(root.path().join(format!("projects/p/{id}.jsonl"))).unwrap();
    let records: Vec<serde_json::Value> = data
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["message"]["content"], "fixture");
    assert_eq!(records[1]["type"], "custom-title");
    assert_eq!(records[1]["customTitle"], "SDK native title");
    let history = registry.read(&owner(), &request(source.clone())).unwrap();
    assert_eq!(history.items.len(), 1);
    assert!(
        matches!(&history.items[0], ResourceItem::Session { session_key, title, .. } if session_key == &key && title == "SDK native title")
    );
    drop(private);
    assert!(!fs::read_dir(root.path()).unwrap().any(|entry| entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".ccdesk-rename-")));
}

// 无关的普通会话空桩不能让已确认身份的其它会话全部失去改名能力。
#[test]
#[allow(non_snake_case)]
fn NativeRename_IsolatedOtherClaudeStubDoesNotBlockTarget_019() {
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let mut g = grant(root.path(), "unused", Arc::new(AtomicBool::new(true)));
    fs::remove_file(root.path().join("projects/p/same.jsonl")).unwrap();
    let id = "00000000-0000-4000-8000-000000000019";
    fs::write(root.path().join(format!("projects/p/{id}.jsonl")), format!("{}\n", serde_json::json!({"type":"user","sessionId":id,"cwd":project.path(),"message":{"content":"target"}}))).unwrap();
    fs::write(
        root.path()
            .join("projects/p/00000000-0000-4000-8000-000000000099.jsonl"),
        "",
    )
    .unwrap();
    g.projects = vec![AdmittedProject {
        id: "project".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
        *project_ids = vec!["project".into()];
    }
    let source = registry.register(g).unwrap();
    let key = serde_json::to_string(&serde_json::json!([
        "local",
        "claude",
        source.source_root_key,
        id
    ]))
    .unwrap();
    let authority = registry.authorize_rename(&owner(), &source, &key).unwrap();
    authority.verify_claude(None).unwrap();
    let private = authority.prepare_claude().unwrap();
    let bridge = private
        .install_bridge(crate::cli::native_rename::claude::embedded_bridge())
        .unwrap();
    let environment = std::env::vars_os().collect();
    let mut child =
        crate::cli::native_rename::claude::command(&environment, &bridge, &private.path)
            .unwrap()
            .spawn()
            .unwrap();
    let result = crate::cli::native_rename::claude::process(
        &mut child,
        &authority,
        "Recovered native title",
        &|| Ok(()),
    );
    let _ = child.kill();
    let _ = child.wait();
    result.unwrap();
    authority
        .verify_claude(Some("Recovered native title"))
        .unwrap();
    let refreshed = registry.read(&owner(), &request(source)).unwrap();
    assert!(refreshed.items.iter().any(|item| matches!(item, ResourceItem::Session { title, .. } if title == "Recovered native title")));
    assert!(fs::read(
        root.path()
            .join("projects/p/00000000-0000-4000-8000-000000000099.jsonl")
    )
    .unwrap()
    .is_empty());
}

// 省略只有明确排除目标身份时才不阻断；跨项目重复、未知子树和目标尾读失败仍拒绝。
#[test]
#[allow(non_snake_case)]
fn NativeRename_IsolationRetainsTargetAndUnknownGuards_020() {
    for scenario in [
        "duplicate",
        "unknown-tree",
        "noncanonical",
        "target-tail",
        "codex-anonymous",
        "codex-known-other",
        "codex-same-id-alias",
    ] {
        let root = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let registry = ScopeRegistry::new(4);
        let mut g = grant(root.path(), "unused", Arc::new(AtomicBool::new(true)));
        fs::remove_file(root.path().join("projects/p/same.jsonl")).unwrap();
        let id = "00000000-0000-4000-8000-000000000020";
        let codex = scenario.starts_with("codex");
        if codex {
            g.cli = CliKind::Codex;
            fs::create_dir(root.path().join("sessions")).unwrap();
            fs::write(root.path().join("sessions/target.jsonl"), format!("{}\n{}\n", serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":project.path(),"source":"cli"}}),serde_json::json!({"type":"event_msg","payload":{"type":"user_message","message":"target"}}))).unwrap();
            let other = if matches!(scenario, "codex-known-other" | "codex-same-id-alias") {
                let other_id = if scenario == "codex-same-id-alias" {
                    id.replace('-', "")
                } else {
                    "00000000-0000-4000-8000-000000000099".into()
                };
                format!(
                    "{}\n",
                    serde_json::json!({"type":"session_meta","payload":{"id":other_id,"source":"cli"}})
                )
            } else {
                String::new()
            };
            fs::write(root.path().join("sessions/other.jsonl"), other).unwrap();
        } else {
            let target = root.path().join(format!("projects/p/{id}.jsonl"));
            let mut data = format!("{}\n", serde_json::json!({"type":"user","sessionId":id,"cwd":project.path(),"message":{"content":"target"}})).into_bytes();
            match scenario {
                "duplicate" => {
                    fs::create_dir(root.path().join("projects/q")).unwrap();
                    fs::write(root.path().join(format!("projects/q/{id}.jsonl")), "").unwrap();
                }
                "unknown-tree" => {
                    fs::create_dir_all(root.path().join("projects/p/session/unknown")).unwrap()
                }
                "noncanonical" => {
                    fs::write(root.path().join("projects/p/unknown.jsonl"), "").unwrap()
                }
                "target-tail" => {
                    for _ in 0..6000 {
                        data.extend_from_slice(
                            b"{\"type\":\"progress\",\"padding\":\"fixture\"}\n",
                        );
                    }
                    data.extend_from_slice(b"\xff\n");
                }
                _ => unreachable!(),
            }
            fs::write(target, data).unwrap();
        }
        g.projects = vec![AdmittedProject {
            id: "project".into(),
            root: Root::open(project.path()).unwrap(),
            paths: vec![project.path().to_owned()],
        }];
        if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
            *project_ids = vec!["project".into()];
        }
        let source = registry.register(g).unwrap();
        let key = serde_json::to_string(&serde_json::json!([
            "local",
            if codex { "codex" } else { "claude" },
            source.source_root_key,
            id
        ]))
        .unwrap();
        let result = registry.authorize_rename(&owner(), &source, &key);
        if scenario == "codex-known-other" {
            assert!(result.is_ok(), "{scenario}");
        } else {
            assert_eq!(
                result.err().unwrap().code,
                "SESSION_ORIGIN_AMBIGUOUS",
                "{scenario}"
            );
        }
    }
}
#[test]
fn incomplete_history_survives_filtering_and_empty_pages() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let mut g = grant(t.path(), "main", Arc::new(AtomicBool::new(true)));
    fs::write(
        t.path().join("projects/p/same.jsonl"),
        format!(
            "{{\"type\":\"custom-title\",\"customTitle\":\"main\"}}\n{}",
            "x".repeat(80 * 1024)
        ),
    )
    .unwrap();
    g.projects = vec![AdmittedProject {
        id: "test-project".into(),
        root: Root::open(t.path()).unwrap(),
        paths: vec![t.path().to_owned()],
    }];
    let source = registry.register(g).unwrap();
    let response = registry.read(&owner(), &request(source)).unwrap();
    assert_eq!(response.state, ProjectionState::Ready);
    assert!(response.items.is_empty());
    assert_eq!(response.history_metadata_incomplete, Some(true));
}
#[test]
fn incomplete_history_response_budget_remains_safe() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let g = grant(t.path(), "main", Arc::new(AtomicBool::new(true)));
    let body = format!(
        "{}\n{}\n",
        serde_json::json!({"type":"user","cwd":format!("/{}", "x".repeat(24_000)),"message":{"content":"task"}}),
        serde_json::json!({"type":"assistant","message":{"content":"x".repeat(80 * 1024)}})
    );
    for index in 0..100 {
        fs::write(t.path().join(format!("projects/p/{index:03}.jsonl")), &body).unwrap();
    }
    let source = registry.register(g).unwrap();
    let response = registry.read(&owner(), &request(source)).unwrap();
    assert_eq!(response.state, ProjectionState::Unavailable);
    assert_eq!(
        response.reason.as_deref(),
        Some("SOURCE_RESPONSE_TOO_LARGE")
    );
    assert!(response.items.is_empty());
    assert_eq!(response.history_metadata_incomplete, None);
}
#[test]
fn two_roots_with_same_native_id_have_separate_references_and_real_reads() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let live = Arc::new(AtomicBool::new(true));
    let a = registry
        .register(grant(&t.path().join("a"), "left", live.clone()))
        .unwrap();
    let b = registry
        .register(grant(&t.path().join("b"), "right", live))
        .unwrap();
    assert_ne!(a.scope_id, b.scope_id);
    assert_ne!(a.source_root_key, b.source_root_key);
    for (source, title) in [(a, "left"), (b, "right")] {
        let r = registry.read(&owner(), &request(source.clone())).unwrap();
        assert_eq!(r.source, source);
        assert_eq!(r.request_epoch, n(9));
        assert_eq!(r.state, ProjectionState::Ready);
        assert!(matches!(&r.items[0],ResourceItem::Session{title:t,..} if t==title));
    }
}
#[test]
fn forged_owner_and_every_reference_dimension_fail_before_reader() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let live = Arc::new(AtomicBool::new(true));
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    let mut g = grant(t.path(), "name", live);
    g.check = Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let source = registry.register(g).unwrap();
    let before = count.load(Ordering::SeqCst);
    for o in [
        Owner {
            epoch: n(2),
            ..owner()
        },
        Owner {
            instance: "peer".into(),
            ..owner()
        },
        Owner {
            window: "peer".into(),
            ..owner()
        },
    ] {
        assert_eq!(
            registry
                .read(&o, &request(source.clone()))
                .unwrap_err()
                .code,
            "FORBIDDEN"
        );
    }
    let mut refs = vec![];
    let mut r = source.clone();
    r.scope_id = "other".into();
    refs.push(r);
    let mut r = source.clone();
    r.instance_id = "other".into();
    refs.push(r);
    let mut r = source.clone();
    r.cli = CliKind::Codex;
    refs.push(r);
    let mut r = source.clone();
    r.source_root_key = "forged".into();
    refs.push(r);
    let mut r = source.clone();
    r.identity_epoch = n(2);
    refs.push(r);
    let mut r = source.clone();
    r.profile_revision = n(2);
    refs.push(r);
    let mut r = source.clone();
    r.basis = SourceBasis::LaunchEnvironment;
    refs.push(r);
    let mut r = source;
    r.target = ScopeTarget::Run {
        run_id: "run".into(),
        generation: 1,
    };
    refs.push(r);
    for r in refs {
        assert!(registry.read(&owner(), &request(r)).is_err());
    }
    assert_eq!(count.load(Ordering::SeqCst), before);
}
#[test]
fn revocation_before_or_during_read_never_returns_stale_items() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let live = Arc::new(AtomicBool::new(true));
    let source = registry
        .register(grant(t.path(), "old", live.clone()))
        .unwrap();
    live.store(false, Ordering::SeqCst);
    assert_eq!(
        registry.read(&owner(), &request(source)).unwrap_err().code,
        "SCOPE_REVOKED"
    );
    let checks = Arc::new(AtomicUsize::new(0));
    let c = checks.clone();
    let mut g = grant(t.path(), "old", Arc::new(AtomicBool::new(true)));
    g.check = Arc::new(move || {
        if c.fetch_add(1, Ordering::SeqCst) < 7 {
            Ok(())
        } else {
            Err("SCOPE_REVOKED")
        }
    });
    let source = registry.register(g).unwrap();
    assert_eq!(
        registry.read(&owner(), &request(source)).unwrap_err().code,
        "SCOPE_REVOKED"
    );
}
#[test]
fn replaced_root_is_unavailable_not_an_empty_ready_projection() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let p = t.path().join("active");
    let source = registry
        .register(grant(&p, "old", Arc::new(AtomicBool::new(true))))
        .unwrap();
    match fs::rename(&p, t.path().join("retired")) {
        Ok(()) => {
            fs::create_dir(&p).unwrap();
            let r = registry.read(&owner(), &request(source)).unwrap();
            assert_eq!(r.state, ProjectionState::Unavailable);
            assert_eq!(r.reason.as_deref(), Some("SOURCE_CHANGED"));
            assert!(r.items.is_empty());
            assert!(!r.has_more);
        }
        Err(e) => {
            #[cfg(not(windows))]
            panic!("unexpected rename denial: {e}");
            #[cfg(windows)]
            {
                // Delete-sharing denial can surface as ERROR_SHARING_VIOLATION
                // rather than Rust's PermissionDenied classification.
                assert!(
                    matches!(e.raw_os_error(), Some(5 | 32)),
                    "unexpected rename error: {e:?}"
                );
                let r = registry.read(&owner(), &request(source)).unwrap();
                assert_eq!(r.state, ProjectionState::Ready);
                assert!(matches!(&r.items[0],ResourceItem::Session{title,..} if title=="old"));
            }
        }
    }
}
#[test]
fn identical_grant_reuses_scope_and_capacity_cannot_grow_without_bound() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(1);
    let live = Arc::new(AtomicBool::new(true));
    let a = registry
        .register(grant(&t.path().join("a"), "a", live.clone()))
        .unwrap();
    assert_eq!(
        a,
        registry
            .register(grant(&t.path().join("a"), "a", live.clone()))
            .unwrap()
    );
    assert_eq!(
        registry
            .register(grant(
                &t.path().join("b"),
                "b",
                Arc::new(AtomicBool::new(true))
            ))
            .unwrap_err()
            .code,
        "SCOPE_CAPACITY"
    );
    live.store(false, Ordering::SeqCst);
    let b = registry
        .register(grant(
            &t.path().join("b"),
            "b",
            Arc::new(AtomicBool::new(true)),
        ))
        .unwrap();
    assert!(b.identity_epoch.get() > a.identity_epoch.get());
    assert!(registry.read(&owner(), &request(a)).is_err());
}

fn project_grant(path: &std::path::Path, ids: &[usize]) -> Grant {
    let mut g = grant(path, "main", Arc::new(AtomicBool::new(true)));
    g.projects = ids
        .iter()
        .map(|id| {
            let project = path.join(format!("work-{id}"));
            fs::create_dir_all(&project).unwrap();
            AdmittedProject {
                id: format!("project-{id}"),
                root: Root::open(&project).unwrap(),
                paths: vec![project],
            }
        })
        .collect();
    g.target = ScopeTarget::Profile {
        profile_id: "p".into(),
        expected_profile_revision: n(1),
        project_ids: g.projects.iter().map(|p| p.id.clone()).collect(),
    };
    g
}

// 逐步注册项目不保留所有历史子集；65 个项目只需要两个仍有效的 scope。
#[test]
#[allow(non_snake_case)]
fn ScopeRegistry_ProjectGrowthRetiresSupersededSets_001() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(2);
    let mut previous = None;
    for count in 1..=64 {
        let source = registry
            .register(project_grant(t.path(), &(0..count).collect::<Vec<_>>()))
            .unwrap();
        if let Some(old) = previous {
            assert_eq!(
                registry.read(&owner(), &request(old)).unwrap_err().code,
                "SCOPE_UNKNOWN"
            );
        }
        previous = Some(source);
    }
    let first_batch = previous.unwrap();
    let tail = registry.register(project_grant(t.path(), &[64])).unwrap();
    assert_eq!(
        registry
            .register(project_grant(t.path(), &(0..64).collect::<Vec<_>>()))
            .unwrap(),
        first_batch
    );
    let extended_tail = registry
        .register(project_grant(t.path(), &[64, 65]))
        .unwrap();
    assert_eq!(
        registry.read(&owner(), &request(tail)).unwrap_err().code,
        "SCOPE_UNKNOWN"
    );
    assert!(registry.read(&owner(), &request(first_batch)).is_ok());
    assert!(registry.read(&owner(), &request(extended_tail)).is_ok());
}

// 不同配置、owner、root-wide 观察和不相交批次不能借扩展规则互相撤销。
#[test]
#[allow(non_snake_case)]
fn ScopeRegistry_ProjectGrowthPreservesOtherAuthorities_002() {
    let t = tempfile::tempdir().unwrap();
    for variant in 0..4 {
        let registry = ScopeRegistry::new(1);
        let source = registry.register(project_grant(t.path(), &[0])).unwrap();
        let mut next = project_grant(t.path(), &[0, 1]);
        match variant {
            0 => {
                next.profile_revision = n(2);
                next.target = ScopeTarget::Profile {
                    profile_id: "p".into(),
                    expected_profile_revision: n(2),
                    project_ids: vec!["project-0".into(), "project-1".into()],
                };
            }
            1 => next.owner.epoch = n(2),
            2 => {
                next.projects.clear();
                next.target = ScopeTarget::Profile {
                    profile_id: "p".into(),
                    expected_profile_revision: n(1),
                    project_ids: vec![],
                };
            }
            _ => next = project_grant(t.path(), &[1, 2]),
        }
        assert_eq!(registry.register(next).unwrap_err().code, "SCOPE_CAPACITY");
        assert!(registry.read(&owner(), &request(source)).is_ok());
    }
}
#[test]
fn malformed_history_keeps_positive_sessions() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let source = registry
        .register(grant(t.path(), "good", Arc::new(AtomicBool::new(true))))
        .unwrap();
    fs::write(
        t.path().join("projects/p/other.jsonl"),
        "SECRET malformed body",
    )
    .unwrap();
    let r = registry.read(&owner(), &request(source)).unwrap();
    assert_eq!(r.state, ProjectionState::Ready);
    assert_eq!(r.items.len(), 1);
    let encoded = serde_json::to_value(&r).unwrap();
    assert_eq!(encoded["historyMetadataIncomplete"], true);
    assert_eq!(
        encoded["historyReadFailures"],
        serde_json::json!(["SOURCE_INVALID"])
    );
    assert!(!encoded.to_string().contains("SECRET"));
}
// 只有无法识别的条目时仍明确不完整，不能伪装为缺失会话证明。
#[test]
fn unsupported_history_is_explicitly_partial() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let source = registry
        .register(grant(t.path(), "good", Arc::new(AtomicBool::new(true))))
        .unwrap();
    fs::write(t.path().join("projects/p/same.jsonl"), "").unwrap();
    fs::create_dir_all(t.path().join("projects/p/same/unknown/nested")).unwrap();
    let r = registry.read(&owner(), &request(source)).unwrap();
    assert_eq!(r.state, ProjectionState::Ready);
    assert!(r.items.is_empty());
    assert_eq!(r.history_metadata_incomplete, Some(true));
    assert_eq!(r.history_read_failures, vec!["SOURCE_UNSUPPORTED"]);
}
// 同一来源中的重复原生ID仍拒绝整个结果，不把歧义当作可略过内容错误。
#[test]
fn duplicate_ids_remain_unavailable() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let source = registry
        .register(grant(t.path(), "good", Arc::new(AtomicBool::new(true))))
        .unwrap();
    fs::create_dir_all(t.path().join("projects/q")).unwrap();
    fs::copy(
        t.path().join("projects/p/same.jsonl"),
        t.path().join("projects/q/same.jsonl"),
    )
    .unwrap();
    let r = registry.read(&owner(), &request(source)).unwrap();
    assert_eq!(r.state, ProjectionState::Unavailable);
    assert_eq!(r.reason.as_deref(), Some("SOURCE_AMBIGUOUS"));
    assert!(r.items.is_empty());
    assert!(r.history_read_failures.is_empty());
}
#[test]
fn pagination_is_explicit_and_invalid_query_never_enters_reader() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let source = registry
        .register(grant(t.path(), "one", Arc::new(AtomicBool::new(true))))
        .unwrap();
    fs::write(
        t.path().join("projects/p/two.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"two\"}\n",
    )
    .unwrap();
    let mut req = request(source);
    req.limit = 1;
    let r = registry.read(&owner(), &req).unwrap();
    assert_eq!(r.items.len(), 1);
    assert!(r.has_more);
    req.offset = 1;
    assert!(!registry.read(&owner(), &req).unwrap().has_more);
    req.query = Some("not-for-history".into());
    assert_eq!(
        registry.read(&owner(), &req).unwrap_err().code,
        "INVALID_REQUEST"
    );
}

// Consecutive History pages belong to one bounded observation; pagination must
// not enumerate and parse the same root again for each 200-row IPC page.
#[test]
fn history_pages_reuse_one_authenticated_observation() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let checks = Arc::new(AtomicUsize::new(0));
    let mut g = grant(t.path(), "main", Arc::new(AtomicBool::new(true)));
    for index in 0..200 {
        fs::write(
            t.path().join(format!("projects/p/{index:03}.jsonl")),
            "{\"type\":\"user\",\"cwd\":\"/repo\",\"message\":{\"content\":\"task\"}}\n",
        )
        .unwrap();
    }
    let observed = checks.clone();
    g.check = Arc::new(move || {
        observed.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let source = registry.register(g).unwrap();
    let mut page = request(source);
    checks.store(0, Ordering::SeqCst);
    let first = registry.read(&owner(), &page).unwrap();
    assert_eq!(first.state, ProjectionState::Ready);
    assert!(first.has_more);
    assert!(checks.load(Ordering::SeqCst) > 200);
    checks.store(0, Ordering::SeqCst);
    page.offset = 100;
    let second = registry.read(&owner(), &page).unwrap();
    assert_eq!(second.state, ProjectionState::Ready);
    assert_eq!(second.observed_at, first.observed_at);
    assert!(
        checks.load(Ordering::SeqCst) < 20,
        "a continuation re-scanned the source"
    );
    assert_eq!(second.items.len(), 100);
}

fn paged_source(
    path: &std::path::Path,
    registry: &ScopeRegistry,
    live: Arc<AtomicBool>,
) -> SourceRef {
    let g = grant(path, "original", live);
    fs::write(
        path.join("projects/p/two.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"two\"}\n",
    )
    .unwrap();
    registry.register(g).unwrap()
}
#[test]
fn background_history_keeps_desktop_continuation_and_its_own_receipt() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let source = paged_source(t.path(), &registry, Arc::new(AtomicBool::new(true)));
    let mut desktop = request(source);
    desktop.limit = 1;
    let first = registry.read(&owner(), &desktop).unwrap();
    assert!(first.has_more);
    let mut background = desktop.clone();
    // Even identical scope and epoch must not let either reader retire the other.
    let receipt = super::BackgroundHistory::new(&|| false);
    assert!(
        registry
            .read_background_history(&owner(), &background, &receipt)
            .unwrap()
            .has_more
    );
    desktop.offset = 1;
    let continuation = registry.read(&owner(), &desktop).unwrap();
    assert_eq!(continuation.state, ProjectionState::Ready);
    assert_eq!(continuation.observed_at, first.observed_at);
    assert_eq!(continuation.items.len(), 1);
    background.offset = 1;
    let second = registry
        .read_background_history(&owner(), &background, &receipt)
        .unwrap();
    assert_eq!(second.state, ProjectionState::Ready);
    assert_eq!(second.items.len(), 1);
    let cancelled = super::BackgroundHistory::new(&|| true);
    assert!(registry
        .read_background_history(&owner(), &background, &cancelled)
        .is_err());
}

#[test]
fn history_snapshot_fresh_load_never_reuses_prior_items() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let source = paged_source(t.path(), &registry, Arc::new(AtomicBool::new(true)));
    let mut req = request(source);
    req.limit = 1;
    assert!(registry.read(&owner(), &req).unwrap().has_more);
    fs::write(
        t.path().join("projects/p/same.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"fresh\"}\n",
    )
    .unwrap();
    req.request_epoch = n(10);
    let fresh = registry.read(&owner(), &req).unwrap();
    assert!(matches!(&fresh.items[0], ResourceItem::Session { title, .. } if title == "fresh"));
    req.request_epoch = n(9);
    req.offset = 1;
    let stale = registry.read(&owner(), &req).unwrap();
    assert_eq!(stale.reason.as_deref(), Some("SOURCE_SNAPSHOT_EXPIRED"));
    assert!(stale.items.is_empty());
}
#[test]
fn history_snapshot_rechecks_revoked_profile_or_project_authority() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let live = Arc::new(AtomicBool::new(true));
    let source = paged_source(t.path(), &registry, live.clone());
    let mut req = request(source);
    req.limit = 1;
    assert!(registry.read(&owner(), &req).unwrap().has_more);
    live.store(false, Ordering::SeqCst);
    req.offset = 1;
    assert_eq!(
        registry.read(&owner(), &req).unwrap_err().code,
        "SCOPE_REVOKED"
    );
}
#[test]
fn history_snapshot_old_scan_cannot_replace_a_newer_load() {
    let t = tempfile::tempdir().unwrap();
    let registry = Arc::new(ScopeRegistry::new(4));
    let entered = Arc::new(std::sync::Barrier::new(2));
    let release = Arc::new(std::sync::Barrier::new(2));
    let old_checks = Arc::new(AtomicUsize::new(0));
    let mut g = grant(t.path(), "original", Arc::new(AtomicBool::new(true)));
    fs::write(
        t.path().join("projects/p/two.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"two\"}\n",
    )
    .unwrap();
    let (e, r, c) = (entered.clone(), release.clone(), old_checks.clone());
    g.check = Arc::new(move || {
        if std::thread::current().name() == Some("old-history-scan")
            && c.fetch_add(1, Ordering::SeqCst) == 2
        {
            e.wait();
            r.wait();
        }
        Ok(())
    });
    let source = registry.register(g).unwrap();
    let mut req = request(source);
    req.limit = 1;
    let (old_registry, old_req) = (registry.clone(), req.clone());
    let old = std::thread::Builder::new()
        .name("old-history-scan".into())
        .spawn(move || old_registry.read(&owner(), &old_req))
        .unwrap();
    entered.wait();
    req.request_epoch = n(10);
    assert!(registry.read(&owner(), &req).unwrap().has_more);
    release.wait();
    let retired = old.join().unwrap().unwrap();
    assert_eq!(retired.reason.as_deref(), Some("SOURCE_CHANGED"));
    req.offset = 1;
    assert_eq!(
        registry.read(&owner(), &req).unwrap().state,
        ProjectionState::Ready
    );
}

#[test]
fn history_snapshot_capacity_ttl_and_final_page_retirement_are_bounded() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let mut requests = Vec::new();
    for index in 0..3 {
        let source = paged_source(
            &t.path().join(index.to_string()),
            &registry,
            Arc::new(AtomicBool::new(true)),
        );
        let mut req = request(source);
        req.limit = 1;
        assert!(registry.read(&owner(), &req).unwrap().has_more);
        requests.push(req);
    }
    assert_eq!(registry.history_pages.lock().unwrap().len(), 3);
    requests[0].offset = 1;
    assert_eq!(
        registry.read(&owner(), &requests[0]).unwrap().state,
        ProjectionState::Ready
    );
    {
        let mut pages = registry.history_pages.lock().unwrap();
        let page = Arc::get_mut(&mut pages[0]).unwrap();
        page.created =
            std::time::Instant::now() - HISTORY_SNAPSHOT_TTL - std::time::Duration::from_millis(1);
    }
    requests[1].offset = 1;
    assert_eq!(
        registry
            .read(&owner(), &requests[1])
            .unwrap()
            .reason
            .as_deref(),
        Some("SOURCE_SNAPSHOT_EXPIRED")
    );
    requests[2].offset = 1;
    let last = registry.read(&owner(), &requests[2]).unwrap();
    assert_eq!(last.state, ProjectionState::Ready);
    assert!(!last.has_more);
    assert!(registry.history_pages.lock().unwrap().is_empty());
}
#[test]
fn history_snapshot_accounts_allocated_capacity_and_retains_partial_flags() {
    let mut title = String::with_capacity(HISTORY_SNAPSHOT_BYTES);
    title.push('x');
    let items = vec![ResourceItem::Session {
        session_key: "key".into(),
        native_session_id: "id".into(),
        project_id: None,
        title,
        title_unknown: None,
        title_source: None,
        metadata_incomplete: None,
        read_failure: None,
        cwd: None,
        updated_at: None,
        created_at: None,
        truncated: true,
        archived: false,
        opencode_archive: None,
    }];
    assert!(history_snapshot_bytes(&items, items.capacity()) > HISTORY_SNAPSHOT_BYTES);
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let source = paged_source(t.path(), &registry, Arc::new(AtomicBool::new(true)));
    fs::write(
        t.path().join("projects/p/bad.jsonl"),
        "{\"type\":\"unknown\"}\n",
    )
    .unwrap();
    let mut req = request(source);
    req.limit = 1;
    let first = registry.read(&owner(), &req).unwrap();
    req.offset = 1;
    let second = registry.read(&owner(), &req).unwrap();
    assert_eq!(second.observed_at, first.observed_at);
    assert_eq!(second.history_metadata_incomplete, Some(true));
    assert_eq!(second.history_read_failures, vec!["SOURCE_UNSUPPORTED"]);
}

#[test]
#[allow(non_snake_case)]
fn HistorySnapshot_CreationTimeCapacityIsBounded_001() {
    let mut created = String::with_capacity(HISTORY_SNAPSHOT_BYTES);
    created.push('x');
    let items = vec![ResourceItem::Session {
        session_key: "key".into(),
        native_session_id: "id".into(),
        project_id: None,
        title: "title".into(),
        title_unknown: None,
        title_source: None,
        metadata_incomplete: None,
        read_failure: None,
        cwd: None,
        updated_at: None,
        created_at: Some(created),
        truncated: false,
        archived: false,
        opencode_archive: None,
    }];
    assert!(history_snapshot_bytes(&items, items.capacity()) > HISTORY_SNAPSHOT_BYTES);
}
#[test]
fn history_snapshot_rechecks_root_and_registered_project_handles() {
    for replace_project in [false, true] {
        let t = tempfile::tempdir().unwrap();
        let registry = ScopeRegistry::new(4);
        let root_path = t.path().join("source");
        let project_path = t.path().join("registered");
        fs::create_dir(&project_path).unwrap();
        let mut g = grant(&root_path, "original", Arc::new(AtomicBool::new(true)));
        for name in ["same", "two"] {
            fs::write(root_path.join(format!("projects/p/{name}.jsonl")), format!("{}\n", serde_json::json!({"type":"user", "cwd":project_path.to_str().unwrap(),"message":{"content":name}}))).unwrap();
        }
        g.projects = vec![AdmittedProject {
            id: "test-project".into(),
            root: Root::open(&project_path).unwrap(),
            paths: vec![project_path.clone()],
        }];
        let source = registry.register(g).unwrap();
        let mut req = request(source);
        req.limit = 1;
        assert!(registry.read(&owner(), &req).unwrap().has_more);
        let replaced = if replace_project {
            &project_path
        } else {
            &root_path
        };
        match fs::rename(replaced, t.path().join("retired")) {
            Ok(()) => {
                fs::create_dir(replaced).unwrap();
                req.offset = 1;
                let unavailable = registry.read(&owner(), &req).unwrap();
                assert_eq!(unavailable.reason.as_deref(), Some("SOURCE_CHANGED"));
                assert!(unavailable.items.is_empty());
            }
            Err(error) => {
                #[cfg(not(windows))]
                panic!("unexpected rename denial: {error}");
                #[cfg(windows)]
                {
                    assert!(
                        matches!(error.raw_os_error(), Some(5 | 32)),
                        "unexpected rename error: {error:?}"
                    );
                    req.offset = 1;
                    assert_eq!(
                        registry.read(&owner(), &req).unwrap().state,
                        ProjectionState::Ready
                    );
                }
            }
        }
    }
}

#[test]
fn review_probe_old_token_miss_cannot_retire_new_same_epoch_snapshot() {
    let t = tempfile::tempdir().unwrap();
    let registry = Arc::new(ScopeRegistry::new(4));
    let entered = Arc::new(std::sync::Barrier::new(2));
    let release = Arc::new(std::sync::Barrier::new(2));
    let checks = Arc::new(AtomicUsize::new(0));
    let mut g = grant(t.path(), "original", Arc::new(AtomicBool::new(true)));
    fs::write(
        t.path().join("projects/p/two.jsonl"),
        "{\"type\":\"custom-title\",\"customTitle\":\"two\"}\n",
    )
    .unwrap();
    let (e, r, c) = (entered.clone(), release.clone(), checks.clone());
    g.check = Arc::new(move || {
        if std::thread::current().name() == Some("old-missing-history-page")
            && c.fetch_add(1, Ordering::SeqCst) == 1
        {
            e.wait();
            r.wait();
        }
        Ok(())
    });
    let source = registry.register(g).unwrap();
    let mut old_req = request(source.clone());
    old_req.limit = 1;
    old_req.offset = 1;
    let old_registry = registry.clone();
    let old = std::thread::Builder::new()
        .name("old-missing-history-page".into())
        .spawn(move || old_registry.read(&owner(), &old_req))
        .unwrap();
    entered.wait();
    let mut new_req = request(source);
    new_req.limit = 1;
    assert!(registry.read(&owner(), &new_req).unwrap().has_more);
    release.wait();
    assert_eq!(
        old.join().unwrap().unwrap().reason.as_deref(),
        Some("SOURCE_CHANGED")
    );
    new_req.offset = 1;
    assert_eq!(
        registry.read(&owner(), &new_req).unwrap().state,
        ProjectionState::Ready,
        "late token miss removed a newer same-epoch snapshot"
    );
}

#[test]
fn old_first_page_retirement_cannot_remove_newer_generation() {
    let t = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let source = paged_source(t.path(), &registry, Arc::new(AtomicBool::new(true)));
    let mut req = request(source.clone());
    req.limit = 1;
    registry.read(&owner(), &req).unwrap();
    let scope = registry.state.lock().unwrap().scopes[&source.scope_id].clone();
    let older = scope.history_generation.load(Ordering::SeqCst);
    req.request_epoch = n(10);
    registry.read(&owner(), &req).unwrap();
    assert_eq!(
        super::retire_history_pages(
            &registry.history_pages,
            &scope.source,
            &scope.history_generation,
            older,
        )
        .unwrap_err()
        .code,
        "SOURCE_CHANGED"
    );
    req.offset = 1;
    assert_eq!(
        registry.read(&owner(), &req).unwrap().state,
        ProjectionState::Ready
    );
}

#[test]
#[allow(non_snake_case)]
fn NativeDelete_BatchObservationSurvivesOtherRootRemoval_081() {
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let registry = ScopeRegistry::new(4);
    let mut g = grant(root.path(), "unused", Arc::new(AtomicBool::new(true)));
    g.cli = CliKind::Codex;
    fs::create_dir(root.path().join("sessions")).unwrap();
    fs::create_dir(root.path().join("archived_sessions")).unwrap();
    g.projects = vec![AdmittedProject {
        id: "p".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
        *project_ids = vec!["p".into()];
    }
    let a = "70000000-0000-4000-8000-000000000001";
    let b = "70000000-0000-4000-8000-000000000002";
    let content = |id: &str| {
        format!(
            "{}\n{}\n",
            serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":project.path().to_str().unwrap(),"timestamp":"2026-11-11T00:00:00Z"}}),
            serde_json::json!({"type":"event_msg","payload":{"type":"token_count","info":{"value":"aa"}}})
        )
    };
    let a_path = root.path().join("archived_sessions/a.jsonl");
    let b_path = root.path().join("archived_sessions/b.jsonl");
    fs::write(&a_path, content(a)).unwrap();
    fs::write(&b_path, content(b)).unwrap();
    let source = registry.register(g).unwrap();
    let key = serde_json::json!(["local", "codex", source.source_root_key, b]).to_string();
    let before = registry.authorize_session(&owner(), &source, &key).unwrap();
    fs::remove_file(&a_path).unwrap();
    let after = registry.authorize_session(&owner(), &source, &key).unwrap();
    assert_eq!(
        before.observation, after.observation,
        "deleting root A must not invalidate unchanged selected root B"
    );
    // 后端实际复核同长度、同 mtime 的目标内容变化，而非仅比较折叠行。
    let thread = serde_json::json!({"id":b,"cwd":project.path().to_str().unwrap(),"path":b_path.to_str().unwrap()});
    assert!(after.check_delete_thread(&thread).is_ok());
    let modified = fs::metadata(&b_path).unwrap().modified().unwrap();
    let original = content(b);
    let changed = original.replace("\"value\":\"aa\"", "\"value\":\"bb\"");
    assert_ne!(original, changed);
    assert_eq!(original.len(), changed.len());
    fs::write(&b_path, changed).unwrap();
    fs::File::options()
        .write(true)
        .open(&b_path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert_ne!(
        after.observation,
        registry
            .authorize_session(&owner(), &source, &key)
            .unwrap()
            .observation
    );
    assert_eq!(
        after.check_delete_thread(&thread).unwrap_err().code,
        "DELETE_PREVIEW_CHANGED"
    );
    drop(before);
    drop(after);
    drop(registry);
}

#[test]
#[allow(non_snake_case)]
fn NativeDelete_AllRolloutsAndConfigRemainBound_082() {
    for change in ["replace", "extra", "foreign", "auto", "active", "config"] {
        let root = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let registry = ScopeRegistry::new(4);
        let mut g = grant(root.path(), "unused", Arc::new(AtomicBool::new(true)));
        g.cli = CliKind::Codex;
        fs::create_dir(root.path().join("sessions")).unwrap();
        fs::create_dir(root.path().join("archived_sessions")).unwrap();
        g.projects = vec![AdmittedProject {
            id: "p".into(),
            root: Root::open(project.path()).unwrap(),
            paths: vec![project.path().to_owned()],
        }];
        if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
            *project_ids = vec!["p".into()];
        }
        let id = "70000000-0000-4000-8000-000000000003";
        let payload = serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":project.path().to_str().unwrap(),"timestamp":"2026-11-11T00:00:00Z"}});
        let content = format!("{payload}\n");
        let path = root.path().join("archived_sessions/one.jsonl");
        fs::write(&path, &content).unwrap();
        let source = registry.register(g).unwrap();
        let key = serde_json::json!(["local", "codex", source.source_root_key, id]).to_string();
        let before = registry.authorize_session(&owner(), &source, &key).unwrap();
        let thread = serde_json::json!({"id":id,"cwd":project.path().to_str().unwrap(),"path":path.to_str().unwrap()});
        assert!(before.check_delete_thread(&thread).is_ok());
        match change {
            "replace" => {
                let modified = fs::metadata(&path).unwrap().modified().unwrap();
                fs::rename(&path, root.path().join("old-rollout")).unwrap();
                fs::write(&path, &content).unwrap();
                fs::File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(modified)
                    .unwrap();
            }
            "extra" => {
                fs::write(root.path().join("archived_sessions/two.jsonl"), &content).unwrap()
            }
            "foreign" | "auto" => {
                let mut other = payload.clone();
                if change == "foreign" {
                    other["payload"]["cwd"] = serde_json::json!(root.path().to_str().unwrap());
                } else {
                    other["payload"]["source"] = serde_json::json!({"subagent":{"thread_spawn":{"parent_thread_id":id,"depth":1}}});
                }
                fs::write(
                    root.path().join("archived_sessions/hidden.jsonl"),
                    format!("{other}\n"),
                )
                .unwrap();
            }
            "active" => fs::write(root.path().join("sessions/other.jsonl"), &content).unwrap(),
            "config" => fs::write(root.path().join("config.toml"), "model = 'changed'\n").unwrap(),
            _ => unreachable!(),
        }
        let after = registry.authorize_session(&owner(), &source, &key);
        assert!(
            after
                .as_ref()
                .map_or(true, |value| value.observation != before.observation),
            "unchanged authority after {change}"
        );
        assert!(
            before.check_delete_thread(&thread).is_err(),
            "write-boundary mutation accepted: {change}"
        );
        drop(after);
        drop(before);
        drop(registry);
    }
}

// 普通配置根必须接受官方 thread/read 的规范路径，仍经原来源能力校验。
#[test]
#[cfg(windows)]
#[allow(non_snake_case)]
fn NativeRename_WindowsCanonicalPath_047() {
    let temp = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let canonical_root = fs::canonicalize(temp.path()).unwrap();
    let selected = std::path::PathBuf::from(
        canonical_root
            .to_str()
            .unwrap()
            .strip_prefix(r"\\?\")
            .unwrap(),
    );
    let live = Arc::new(AtomicBool::new(true));
    let registry = ScopeRegistry::new(4);
    let mut g = grant(&selected, "unused", live.clone());
    g.cli = CliKind::Codex;
    g.projects = vec![AdmittedProject {
        id: "project".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
        *project_ids = vec!["project".into()];
    }
    fs::create_dir(selected.join("sessions")).unwrap();
    let path = selected.join("sessions/rollout.jsonl");
    let id = "00000000-0000-4000-8000-000000000047";
    fs::write(
        &path,
        format!(
            "{}\n",
            serde_json::json!({
                "type":"session_meta", "payload":{"id":id,"cwd":project.path(),"source":"cli"}
            })
        ),
    )
    .unwrap();
    let source = registry.register(g).unwrap();
    let key = serde_json::to_string(&serde_json::json!([
        "local",
        "codex",
        source.source_root_key,
        id
    ]))
    .unwrap();
    let authority = registry.authorize_rename(&owner(), &source, &key).unwrap();
    let mut thread =
        serde_json::json!({"id":id,"cwd":project.path(),"path":fs::canonicalize(&path).unwrap()});
    authority.check_thread(&thread).unwrap();
    // 连续两次名称写入都必须完成官方前后回读，不凭已有名称跳过来源校验。
    for title in ["First title", "Second title"] {
        let mut after = thread.clone();
        after["name"] = serde_json::json!(title);
        let mut replies = std::collections::VecDeque::from([
            serde_json::json!({"id":1,"result":{}}),
            serde_json::json!({"id":2,"result":{"thread":thread}}),
            serde_json::json!({"id":3,"result":{}}),
            serde_json::json!({"id":4,"result":{"thread":after}}),
        ]);
        let mut writes = 0;
        crate::cli::native_rename::exchange(
            id,
            title,
            &mut |message| {
                if message["method"] == "thread/name/set" {
                    writes += 1;
                }
                Ok(())
            },
            &mut |_| Ok(replies.pop_front().unwrap()),
            &|thread| authority.check_thread(thread),
        )
        .unwrap();
        assert_eq!(writes, 1);
        thread = after;
    }
    // 逻辑路径不存在时，规范根匹配仍允许既有的精确压缩副本校验。
    let bytes = fs::read(&path).unwrap();
    fs::write(
        path.with_extension("jsonl.zst"),
        zstd::stream::encode_all(bytes.as_slice(), 1).unwrap(),
    )
    .unwrap();
    fs::remove_file(&path).unwrap();
    authority.check_thread(&thread).unwrap();
    let mut foreign = thread.clone();
    foreign["path"] = serde_json::json!(fs::canonicalize(project.path())
        .unwrap()
        .join("sessions/rollout.jsonl"));
    assert_eq!(
        authority.check_thread(&foreign).unwrap_err().code,
        "SOURCE_PATH_REJECTED"
    );
    let mut traversal = thread.clone();
    traversal["path"] = serde_json::json!(format!(
        r"{}\sessions\..\sessions\rollout.jsonl",
        canonical_root.display()
    ));
    assert_eq!(
        authority.check_thread(&traversal).unwrap_err().code,
        "SOURCE_PATH_REJECTED"
    );
    live.store(false, Ordering::SeqCst);
    assert_eq!(
        authority.check_thread(&thread).unwrap_err().code,
        "SCOPE_REVOKED"
    );
}

#[cfg(windows)]
#[test]
#[allow(non_snake_case)]
fn OpenCodeArchive_PinsBeforeReadingIdentity_010() {
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let filename = root.path().join("custom.db");
    let moved = root.path().join("replaced.db");
    let db = rusqlite::Connection::open(&filename).unwrap();
    db.execute_batch(include_str!("fixtures/opencode-schema-1.19.0.sql"))
        .unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL").unwrap();
    db.execute("INSERT INTO project (id,worktree,time_created,time_updated,sandboxes) VALUES ('p',?1,1,1,'[]')",[project.path().to_str().unwrap()]).unwrap();
    db.execute("INSERT INTO session (id,project_id,slug,directory,title,version,cost,tokens_input,tokens_output,tokens_reasoning,tokens_cache_read,tokens_cache_write,time_created,time_updated) VALUES ('ses_fixture','p','fixture',?1,'Old','1.19.0',0,0,0,0,0,0,1,1)",[project.path().to_str().unwrap()]).unwrap();
    drop(db);
    let mut g = grant(root.path(), "unused", Arc::new(AtomicBool::new(true)));
    g.cli = CliKind::Opencode;
    g.root = Root::open_sqlite(root.path(), "custom.db").unwrap();
    g.projects = vec![AdmittedProject {
        id: "p".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
        *project_ids = vec!["p".into()];
    }
    let enabled = Arc::new(AtomicBool::new(false));
    let count = Arc::new(AtomicUsize::new(0));
    let blocked = Arc::new(AtomicBool::new(false));
    let (on, counter, result, a, b) = (
        enabled.clone(),
        count.clone(),
        blocked.clone(),
        filename.clone(),
        moved.clone(),
    );
    g.check = Arc::new(move || {
        if on.load(Ordering::SeqCst) && counter.fetch_add(1, Ordering::SeqCst) == 1 {
            result.store(fs::rename(&a, &b).is_err(), Ordering::SeqCst);
        }
        Ok(())
    });
    let registry = ScopeRegistry::new(8);
    let source = registry.register(g).unwrap();
    let key = serde_json::to_string(&serde_json::json!([
        "local",
        "opencode",
        source.source_root_key,
        "ses_fixture"
    ]))
    .unwrap();
    let mut foreign = owner();
    foreign.epoch = n(2);
    assert_eq!(
        registry
            .authorize_opencode_archive(&foreign, &source, &key)
            .err()
            .unwrap()
            .code,
        "FORBIDDEN"
    );
    assert!(!root.path().join("custom.db-journal").exists());
    enabled.store(true, Ordering::SeqCst);
    let (authority, pins) = registry
        .authorize_opencode_archive(&owner(), &source, &key)
        .unwrap();
    assert!(blocked.load(Ordering::SeqCst));
    assert_eq!(authority.native_id, "ses_fixture");
    assert!(fs::rename(&filename, &moved).is_err());
    drop(pins);
    fs::rename(&filename, &moved).unwrap();
}

#[test]
#[cfg(windows)]
#[allow(non_snake_case)]
fn NativeArchive_CanonicalCwdUsesVerifiedProjectSpellings_049() {
    for compressed in [false, true] {
        for admit_canonical in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let project = tempfile::tempdir().unwrap();
            let foreign = tempfile::tempdir().unwrap();
            let selected = project.path().to_owned();
            let canonical = fs::canonicalize(&selected).unwrap();
            assert_ne!(selected, canonical);
            let registry = ScopeRegistry::new(4);
            let live = Arc::new(AtomicBool::new(true));
            let mut g = grant(root.path(), "unused", live.clone());
            g.cli = CliKind::Codex;
            let mut paths = vec![selected.clone()];
            if admit_canonical {
                paths.push(canonical.clone());
            }
            g.projects = vec![
                AdmittedProject {
                    id: "project".into(),
                    root: Root::open(&selected).unwrap(),
                    paths,
                },
                AdmittedProject {
                    id: "foreign".into(),
                    root: Root::open(foreign.path()).unwrap(),
                    paths: vec![
                        foreign.path().to_owned(),
                        fs::canonicalize(foreign.path()).unwrap(),
                    ],
                },
            ];
            if let ScopeTarget::Profile { project_ids, .. } = &mut g.target {
                *project_ids = vec!["project".into(), "foreign".into()];
            }
            fs::create_dir(root.path().join("sessions")).unwrap();
            fs::create_dir(root.path().join("archived_sessions")).unwrap();
            let id = "00000000-0000-4000-8000-000000000049";
            let logical = root.path().join("sessions/rollout.jsonl");
            let file = if compressed {
                logical.with_extension("jsonl.zst")
            } else {
                logical.clone()
            };
            let metadata = serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":selected,"source":"cli"}});
            let bytes = format!("{metadata}\n");
            fs::write(
                &file,
                if compressed {
                    zstd::stream::encode_all(bytes.as_bytes(), 1).unwrap()
                } else {
                    bytes.as_bytes().to_vec()
                },
            )
            .unwrap();
            let source = registry.register(g).unwrap();
            let key = serde_json::json!(["local", "codex", source.source_root_key, id]).to_string();
            let authority = registry.authorize_rename(&owner(), &source, &key).unwrap();
            let selected_thread = serde_json::json!({"id":id,"cwd":selected,"path":logical});
            authority.check_thread(&selected_thread).unwrap();
            // 原生 SQLite 可使用规范 cwd，rollout 仍保留已选项目的原始拼法。
            let thread = serde_json::json!({"id":id,"cwd":canonical,"path":logical});
            if !admit_canonical {
                assert_eq!(
                    authority.check_thread(&thread).unwrap_err().code,
                    "SESSION_ORIGIN_AMBIGUOUS"
                );
                drop(authority);
                drop(registry);
                continue;
            }
            authority.check_thread(&thread).unwrap();
            for wrong_cwd in [
                fs::canonicalize(foreign.path()).unwrap(),
                std::path::PathBuf::from(format!("{}-neighbor", canonical.display())),
            ] {
                let mut wrong = thread.clone();
                wrong["cwd"] = serde_json::json!(wrong_cwd);
                assert_eq!(
                    authority.check_thread(&wrong).unwrap_err().code,
                    "SESSION_ORIGIN_AMBIGUOUS"
                );
            }
            live.store(false, Ordering::SeqCst);
            assert_eq!(
                authority.check_thread(&thread).unwrap_err().code,
                "SCOPE_REVOKED"
            );
            live.store(true, Ordering::SeqCst);
            let archived = root
                .path()
                .join("archived_sessions")
                .join(file.file_name().unwrap());
            fs::rename(&file, &archived).unwrap();
            let mut after = thread;
            after["path"] = serde_json::json!(root.path().join("archived_sessions/rollout.jsonl"));
            authority.check_archived_thread(&after).unwrap();
            live.store(false, Ordering::SeqCst);
            assert_eq!(
                authority.check_archived_thread(&after).unwrap_err().code,
                "SCOPE_REVOKED"
            );
            drop(authority);
            drop(registry);
        }
    }
}

#[cfg(all(windows, feature = "remote-observer"))]
#[test]
fn remote_catalogue_accepts_bounded_codex_display_sampling_without_losing_archive_evidence() {
    use crate::cli::native_projection::catalogue_history_source::RetainedHistory;
    use cc_desk_remote_security::session_catalogue::ArchiveEvidence;

    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let mut configured = grant(root.path(), "unused", Arc::new(AtomicBool::new(true)));
    configured.cli = CliKind::Codex;
    configured.projects = vec![AdmittedProject {
        id: "p".into(),
        root: Root::open(project.path()).unwrap(),
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut configured.target {
        *project_ids = vec!["p".into()];
    }
    for (i, folder) in ["sessions", "archived_sessions"].into_iter().enumerate() {
        fs::create_dir(root.path().join(folder)).unwrap();
        for compressed in [false, true] {
            let number = i * 2 + usize::from(compressed);
            let id = format!("70000000-0000-4000-8000-{number:012}");
            let meta = serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":project.path(),"source":"cli"}});
            let prompt = serde_json::json!({"type":"event_msg","payload":{"type":"user_message","message":"private prompt"}});
            let lengthy = serde_json::json!({"type":"event_msg","payload":{"type":"agent_message","message":"a".repeat(256 * 1024)}});
            // Cross both rollout formats with and without an observed display prompt.
            let prompt_is_late = (i == 0) == compressed;
            let fixture = if prompt_is_late {
                format!("{meta}\n{lengthy}\n{prompt}\n")
            } else {
                format!("{meta}\n{prompt}\n{lengthy}\n")
            };
            let bytes = if compressed {
                zstd::stream::encode_all(fixture.as_bytes(), 1).unwrap()
            } else {
                fixture.into_bytes()
            };
            let suffix = if compressed { ".jsonl.zst" } else { ".jsonl" };
            let file = root
                .path()
                .join(folder)
                .join(format!("rollout-{id}{suffix}"));
            fs::write(file, bytes).unwrap();
        }
    }
    let registry = ScopeRegistry::new(4);
    let source = registry.register(configured).unwrap();
    let local_page = registry.read(&owner(), &request(source.clone())).unwrap();
    assert_eq!(local_page.history_metadata_incomplete, Some(true));
    assert!(local_page.history_read_failures.is_empty());
    assert_eq!(local_page.items.len(), 4);

    let retained = RetainedHistory::from_owner_scope(source).unwrap();
    let receipt = super::BackgroundHistory::new(&|| false);
    let rows = retained
        .read(
            n(10),
            || Ok(()),
            |request| registry.read_background_history(&owner(), request, &receipt),
        )
        .unwrap();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row.title == "Codex session"));
    assert_eq!(
        rows.iter()
            .filter(|row| row.archive == ArchiveEvidence::Archived)
            .count(),
        2
    );
    let mut inventory = cc_desk_remote_security::session_catalogue::OrdinaryPortfolio::default();
    inventory.push(retained.key(), rows).unwrap();
    assert_eq!(inventory.finish().unwrap().len(), 2);

    // A badly formed line in the optional display-name index must not make
    // independently validated session and archive metadata unavailable.
    let names = root.path().join("session_index.jsonl");
    fs::write(&names, "{malformed title index}\n").unwrap();
    let rows = retained
        .read(
            n(11),
            || Ok(()),
            |request| registry.read_background_history(&owner(), request, &receipt),
        )
        .expect("a damaged optional title index must not block the remote inventory");
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row.title == "Codex session"));
    assert_eq!(
        rows.iter()
            .filter(|row| row.archive == ArchiveEvidence::Archived)
            .count(),
        2
    );
    fs::remove_file(names).unwrap();

    // The active/archived ambiguity is still a real inventory failure, even
    // when every physical copy has a valid identity header.
    let active = root
        .path()
        .join("sessions/rollout-70000000-0000-4000-8000-000000000000.jsonl");
    let conflicting = root
        .path()
        .join("archived_sessions")
        .join(active.file_name().unwrap());
    fs::copy(&active, &conflicting).unwrap();
    let failure = retained
        .read(
            n(12),
            || Ok(()),
            |request| registry.read_background_history(&owner(), request, &receipt),
        )
        .unwrap_err();
    assert_eq!(failure.code, "REMOTE_CATALOGUE_INCOMPLETE_HISTORY");
    fs::remove_file(conflicting).unwrap();

    // A missing session identity is a genuine omission, not display sampling.
    fs::write(
        root.path().join("sessions/unreadable.jsonl"),
        "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"no identity\"}}\n",
    )
    .unwrap();
    let failure = retained
        .read(
            n(13),
            || Ok(()),
            |request| registry.read_background_history(&owner(), request, &receipt),
        )
        .unwrap_err();
    assert_eq!(failure.code, "REMOTE_CATALOGUE_INCOMPLETE_HISTORY");
}

#[cfg(all(windows, feature = "remote-observer"))]
#[test]
fn remote_catalogue_accepts_bounded_claude_display_sampling_with_exact_archive_inventory() {
    use crate::cli::native_projection::catalogue_history_source::{
        ClaudeArchiveProject, ClaudeArchiveSnapshot, RetainedHistory,
    };
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let mut configured = grant(root.path(), "unused", Arc::new(AtomicBool::new(true)));
    fs::remove_file(root.path().join("projects/p/same.jsonl")).unwrap();
    let project_root = Root::open(project.path()).unwrap();
    let root_key = project_root.key().to_owned();
    configured.projects = vec![AdmittedProject {
        id: "p".into(),
        root: project_root,
        paths: vec![project.path().to_owned()],
    }];
    if let ScopeTarget::Profile { project_ids, .. } = &mut configured.target {
        *project_ids = vec!["p".into()];
    }
    let id = "80000000-0000-4000-8000-000000000001";
    let records = [
        serde_json::json!({"type":"user","sessionId":id,"cwd":project.path(),"message":{"content":"private prompt"}}),
        serde_json::json!({"type":"assistant","sessionId":id,"message":{"content":"a".repeat(256 * 1024)}}),
    ];
    let fixture = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    fs::write(
        root.path().join("projects/p").join(format!("{id}.jsonl")),
        fixture,
    )
    .unwrap();
    let registry = ScopeRegistry::new(4);
    let source = registry.register(configured).unwrap();
    let local_page = registry.read(&owner(), &request(source.clone())).unwrap();
    assert_eq!(local_page.history_metadata_incomplete, Some(true));
    assert_eq!(local_page.items.len(), 1);
    assert!(local_page.history_read_failures.is_empty());
    let retained = RetainedHistory::from_owner_scope(source).unwrap();
    let archive = ClaudeArchiveSnapshot::new(
        std::collections::BTreeMap::from([(
            "p".into(),
            ClaudeArchiveProject {
                root: root_key,
                aliases: Default::default(),
            },
        )]),
        Default::default(),
    )
    .unwrap();
    let receipt = super::BackgroundHistory::new(&|| false);
    let rows = retained
        .read_scoped_history(
            n(10),
            || Ok(()),
            |request| registry.read_background_history(&owner(), request, &receipt),
            Some(&archive),
            false,
        )
        .unwrap();
    let mut inventory = cc_desk_remote_security::session_catalogue::OrdinaryPortfolio::default();
    inventory
        .push(
            retained.key(),
            rows.into_iter().map(|row| row.display).collect(),
        )
        .unwrap();
    assert_eq!(inventory.finish().unwrap().len(), 1);
}
