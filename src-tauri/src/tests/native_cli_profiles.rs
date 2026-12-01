use crate::cli::profiles::{resolve_override, EnvValue, Override, Profile};
use crate::cli::types::CliKind;
use serde_json::json;

#[test]
fn D06_Override_FalseUnsetEmpty_01() {
    assert_eq!(
        resolve_override(Override::Set(false), Some(true)),
        Some(false)
    );
    assert_eq!(resolve_override(Override::<bool>::Unset, Some(true)), None);
    assert_eq!(resolve_override(Override::Inherit, Some(true)), Some(true));
    assert_eq!(
        resolve_override(Override::Set(String::new()), Some("old".into())),
        Some(String::new())
    );
    assert_eq!(
        resolve_override(
            Override::Set(Vec::<String>::new()),
            Some(vec!["old".into()])
        ),
        Some(vec![])
    );
}

#[test]
fn D06_Override_WireShape_02() {
    let cases = [
        (json!({"mode":"inherit"}), Override::Inherit),
        (json!({"mode":"set","value":false}), Override::Set(false)),
        (json!({"mode":"unset"}), Override::Unset),
    ];
    for (value, expected) in cases {
        let parsed: Override<bool> = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(parsed, expected);
        assert_eq!(serde_json::to_value(parsed).unwrap(), value);
    }
    for value in [
        json!({"mode":"set"}),
        json!({"mode":"unset","value":true}),
        json!(null),
        json!({"mode":"other"}),
    ] {
        assert!(serde_json::from_value::<Override<bool>>(value).is_err());
    }
}

#[test]
fn D06_Legacy_IsClaudeOnly_03() {
    let legacy = json!({"defaultSkipPermissions":true,"claudeEnvVars":{"SYNTHETIC_SECRET":"not-real"},"future":"preserve"});
    let mut claude = Profile::new("legacyClaude", CliKind::Claude);
    assert_eq!(claude.resolve_skip_permissions(Some(&legacy)), Some(true));
    claude.skip_permissions = Override::Set(false);
    assert_eq!(claude.resolve_skip_permissions(Some(&legacy)), Some(false));
    claude.skip_permissions = Override::Unset;
    assert_eq!(claude.resolve_skip_permissions(Some(&legacy)), None);
    assert_eq!(
        Profile::new("codex", CliKind::Codex).resolve_skip_permissions(Some(&legacy)),
        None
    );
    assert_eq!(
        Profile::new("newClaude", CliKind::Claude).resolve_skip_permissions(Some(&legacy)),
        None
    );
    assert!(!serde_json::to_string(&claude).unwrap().contains("not-real"));
}

#[test]
fn D06_Profile_RejectsImplicitSecretAndCodexBypass_04() {
    let mut p = Profile::new("codex", CliKind::Codex);
    p.skip_permissions = Override::Set(true);
    assert!(p.validate().is_err());
    p.skip_permissions = Override::Inherit;
    p.env.insert(
        "TOKEN".into(),
        Override::Set(EnvValue::Literal {
            value: "fixture".into(),
            non_secret: false,
        }),
    );
    assert!(p.validate().is_err());
    p.env.insert(
        "TOKEN".into(),
        Override::Set(EnvValue::HostRef {
            name: "EXTERNAL_TOKEN".into(),
        }),
    );
    assert!(p.validate().is_ok());
    p.env.insert("BAD=KEY".into(), Override::Unset);
    assert!(p.validate().is_err());
}

#[test]
fn D06_Profile_RejectsWrongLegacyOwnerAndNul_05() {
    assert!(Profile::new("legacyClaude", CliKind::Codex)
        .validate()
        .is_err());
    let mut p = Profile::new("claude", CliKind::Claude);
    p.default_args = Override::Set(vec!["fixture\0secret".into()]);
    let error = p.validate().unwrap_err();
    assert!(!error.to_string().contains("fixture"));
}

#[cfg(all(windows, feature = "remote-observer"))]
#[test]
fn RemoteCatalogue_WorkspaceRevisionReopensAndValidatesChangedBytes() {
    use crate::cli::storage::{WorkspaceDocument, WorkspaceRepository};
    use crate::cli::types::WireU64;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace.json");
    let repo = WorkspaceRepository::open(path.clone()).unwrap();
    assert_eq!(repo.read_verified_revision().unwrap().get(), 0);

    let mut document = WorkspaceDocument {
        revision: WireU64::parse("17").unwrap(),
        ..Default::default()
    };
    let lint = |bytes: &[u8]| {
        std::fs::write(&path, bytes).unwrap();
        match repo.read() {
            Ok(expected) => assert_eq!(repo.read_verified_revision().unwrap(), expected.revision),
            Err(expected) => assert_eq!(
                repo.read_verified_revision().unwrap_err().code,
                expected.code
            ),
        }
    };
    let original = serde_json::to_vec(&document).unwrap();
    lint(&original);

    // Warm through a repository clone; only successfully checked bytes may be reused.
    assert_eq!(repo.clone().read_verified_revision().unwrap().get(), 17);
    let mut same_revision = serde_json::to_value(&document).unwrap();
    same_revision["profiles"]["changed"] = json!(null);
    let invalid = serde_json::to_vec(&same_revision).unwrap();
    lint(&invalid);
    assert_eq!(
        repo.read_verified_revision().unwrap_err().code,
        "WORKSPACE_INVALID"
    );
    same_revision["schemaVersion"] = json!(2);
    lint(&serde_json::to_vec(&same_revision).unwrap());
    assert_eq!(
        repo.read_verified_revision().unwrap_err().code,
        "UNSUPPORTED_SCHEMA"
    );
    lint(&vec![b' '; 8 * 1024 * 1024 + 1]);
    assert_eq!(
        repo.read_verified_revision().unwrap_err().code,
        "WORKSPACE_TOO_LARGE"
    );

    document.revision = WireU64::parse("18").unwrap();
    lint(&serde_json::to_vec(&document).unwrap());
    assert_eq!(repo.read_verified_revision().unwrap().get(), 18);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(repo.read_verified_revision().unwrap().get(), 0);
    std::fs::create_dir(&path).unwrap();
    assert_eq!(
        repo.read_verified_revision().unwrap_err().code,
        "UNSAFE_WORKSPACE_PATH"
    );
}

#[cfg(all(windows, feature = "remote-observer"))]
#[test]
#[ignore = "timing probe; run locally with --ignored --nocapture"]
fn RemoteCatalogue_WorkspaceRevisionBenchmark() {
    use crate::cli::storage::{WorkspaceDocument, WorkspaceRepository};
    use std::hint::black_box;
    use std::time::Instant;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace.json");
    let repo = WorkspaceRepository::open(path.clone()).unwrap();
    for count in [3, 24, 96] {
        let mut document = WorkspaceDocument::default();
        for i in 0..count {
            let id = format!("profile{i}");
            let cli = [CliKind::Codex, CliKind::Claude, CliKind::Opencode][i % 3];
            document.profiles.insert(id.clone(), Profile::new(&id, cli));
        }
        let bytes = serde_json::to_vec(&document).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let start = Instant::now();
        let expected = black_box(repo.read().unwrap().revision);
        let baseline_first = start.elapsed();
        let start = Instant::now();
        assert_eq!(black_box(repo.read_verified_revision().unwrap()), expected);
        let cached_first = start.elapsed();
        let mut baseline = Vec::new();
        let mut cached = Vec::new();
        let mut measure = |new| {
            let start = Instant::now();
            let out = if new {
                repo.read_verified_revision().unwrap()
            } else {
                repo.read().unwrap().revision
            };
            assert_eq!(black_box(out), expected);
            if new {
                cached.push(start.elapsed());
            } else {
                baseline.push(start.elapsed());
            }
        };
        for i in 0..400 {
            measure(i % 2 == 0);
            measure(i % 2 != 0);
        }
        baseline.sort_unstable();
        cached.sort_unstable();
        println!(
            "profiles={count} bytes={} first_us={}/{} repeated_us_p50={}/{} p95={}/{} (baseline/optimized)",
            bytes.len(), baseline_first.as_micros(), cached_first.as_micros(),
            baseline[200].as_micros(), cached[200].as_micros(),
            baseline[380].as_micros(), cached[380].as_micros()
        );
    }
}
