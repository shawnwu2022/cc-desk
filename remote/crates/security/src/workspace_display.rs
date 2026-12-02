//! Display-only values for an explicitly approved mobile workspace projection.
//! This module cannot obtain project data, establish pairing or authorize an operation.

const MAX_ALIAS_BYTES: usize = 96;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectDisplayAlias(String);

impl ProjectDisplayAlias {
    /// Accepts a manually provided desktop display alias; never pass a path fallback.
    pub fn from_explicit(value: &str) -> Option<Self> {
        Self::is_valid(value).then(|| Self(value.to_owned()))
    }

    pub(crate) fn is_valid(value: &str) -> bool {
        !value.is_empty()
            && value.len() <= MAX_ALIAS_BYTES
            && value == value.trim()
            && value != "."
            && value != ".."
            && !value.chars().any(|c| {
                c.is_control()
                    || matches!(c, '/' | '\\' | ':' | '\u{200e}' | '\u{200f}'
                        | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceProvider {
    Claude,
    Codex,
    OpenCode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceProjectRow {
    pub alias: ProjectDisplayAlias,
    pub providers: Vec<WorkspaceProvider>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum WorkspaceDisplayError {
    TooManyProjects,
}

/// Translate already-authorized source rows. The caller must retain and
/// validate the exact pairing and scope before *and* after using this projection.
pub fn project_display_rows<'a>(
    admitted: impl IntoIterator<Item = (&'a str, &'a [WorkspaceProvider])>,
) -> Result<Vec<WorkspaceProjectRow>, WorkspaceDisplayError> {
    let mut rows = Vec::new();
    for (index, (alias, provider_set)) in admitted.into_iter().enumerate() {
        if index >= MAX_WORKSPACE_PROJECTS {
            return Err(WorkspaceDisplayError::TooManyProjects);
        }
        let Some(alias) = ProjectDisplayAlias::from_explicit(alias) else {
            continue;
        };
        // Only the typed provider variants can leave this read model.
        let providers: Vec<_> = [
            WorkspaceProvider::Claude,
            WorkspaceProvider::Codex,
            WorkspaceProvider::OpenCode,
        ]
        .into_iter()
        .filter(|provider| provider_set.contains(provider))
        .collect();
        if !providers.is_empty() {
            // Identical display names are not identities; never collapse them.
            rows.push(WorkspaceProjectRow { alias, providers });
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_rows_keep_distinct_same_name_projects_and_never_fall_back_to_paths() {
        use WorkspaceProvider::{Claude, Codex};
        let rows = project_display_rows([
            ("demo", &[Codex, Codex][..]),
            ("demo", &[Claude][..]),
            ("C:\\private\\example", &[Codex][..]),
            ("", &[Claude][..]),
            ("empty", &[][..]),
        ])
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].alias.as_str(), "demo");
        assert_eq!(rows[1].alias.as_str(), "demo");
        assert_eq!(rows[0].providers, vec![Codex]);
        assert_eq!(rows[1].providers, vec![Claude]);
    }

    #[test]
    fn project_rows_bound_the_entire_admitted_input_even_if_nothing_is_visible() {
        assert_eq!(
            project_display_rows(std::iter::repeat_n(("", &[][..]), 65)),
            Err(WorkspaceDisplayError::TooManyProjects)
        );
    }

    #[test]
    fn workspace_display_accepts_only_explicit_bounded_aliases() {
        let good = ProjectDisplayAlias::from_explicit("会话工具").expect("safe alias");
        assert_eq!(good.as_str(), "会话工具");
        assert!(ProjectDisplayAlias::from_explicit(&"a".repeat(96)).is_some());
        for bad in [
            "",
            " ",
            " demo",
            "demo ",
            "C:\\repo",
            "/workspace/check",
            "a/b",
            "https://demo",
            ".",
            "..",
            "demo\nname",
            "x\u{202e}y",
            "x\u{2066}y",
        ] {
            assert!(
                ProjectDisplayAlias::from_explicit(bad).is_none(),
                "accepted {bad:?}"
            );
        }
        assert!(ProjectDisplayAlias::from_explicit(&"测".repeat(33)).is_none());
    }
}

pub const MAX_WORKSPACE_SNAPSHOT_BYTES: usize = 16 * 1024;
const MAX_WORKSPACE_PROJECTS: usize = 64;
const WORKSPACE_SNAPSHOT_VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidWorkspaceSnapshot;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotWire {
    version: u8,
    projects: Vec<ProjectWire>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectWire {
    alias: String,
    providers: Vec<WorkspaceProvider>,
}

fn valid_providers(providers: &[WorkspaceProvider]) -> bool {
    (1..=3).contains(&providers.len())
        && providers
            .iter()
            .enumerate()
            .all(|(index, provider)| !providers[..index].contains(provider))
}

pub fn encode_project_snapshot(
    rows: &[WorkspaceProjectRow],
) -> Result<Vec<u8>, InvalidWorkspaceSnapshot> {
    if rows.len() > MAX_WORKSPACE_PROJECTS
        || rows.iter().any(|row| !valid_providers(&row.providers))
    {
        return Err(InvalidWorkspaceSnapshot);
    }
    let snapshot = SnapshotWire {
        version: WORKSPACE_SNAPSHOT_VERSION,
        projects: rows
            .iter()
            .map(|row| ProjectWire {
                alias: row.alias.as_str().to_owned(),
                providers: row.providers.clone(),
            })
            .collect(),
    };
    let bytes = serde_json::to_vec(&snapshot).map_err(|_| InvalidWorkspaceSnapshot)?;
    if bytes.len() > MAX_WORKSPACE_SNAPSHOT_BYTES {
        return Err(InvalidWorkspaceSnapshot);
    }
    Ok(bytes)
}

pub fn decode_project_snapshot(
    bytes: &[u8],
) -> Result<Vec<WorkspaceProjectRow>, InvalidWorkspaceSnapshot> {
    if bytes.len() > MAX_WORKSPACE_SNAPSHOT_BYTES {
        return Err(InvalidWorkspaceSnapshot);
    }
    let snapshot: SnapshotWire =
        serde_json::from_slice(bytes).map_err(|_| InvalidWorkspaceSnapshot)?;
    if snapshot.version != WORKSPACE_SNAPSHOT_VERSION
        || snapshot.projects.len() > MAX_WORKSPACE_PROJECTS
    {
        return Err(InvalidWorkspaceSnapshot);
    }
    snapshot
        .projects
        .into_iter()
        .map(|row| {
            if !valid_providers(&row.providers) {
                return Err(InvalidWorkspaceSnapshot);
            }
            let alias =
                ProjectDisplayAlias::from_explicit(&row.alias).ok_or(InvalidWorkspaceSnapshot)?;
            Ok(WorkspaceProjectRow {
                alias,
                providers: row.providers,
            })
        })
        .collect()
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    #[test]
    fn project_wire_roundtrip_does_not_collapse_same_name_rows() {
        let rows = project_display_rows([
            ("Demo", &[WorkspaceProvider::Codex][..]),
            ("Demo", &[WorkspaceProvider::OpenCode][..]),
        ])
        .unwrap();
        let bytes = encode_project_snapshot(&rows).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            serde_json::json!({"version": 1, "projects": [
                {"alias": "Demo", "providers": ["codex"]},
                {"alias": "Demo", "providers": ["opencode"]}
            ]})
        );
        assert_eq!(decode_project_snapshot(&bytes).unwrap(), rows);
    }

    #[test]
    fn validates_shape_version_names_and_budget() {
        for bad in [
            r#"{"mode":"sessions","rows":[]}"#,
            r#"{"version":2,"projects":[]}"#,
            r#"{"version":1,"projects":[],"path":"private"}"#,
            r#"{"version":1,"projects":[{"alias":"Demo","providers":["claude"],"id":"private"}]}"#,
            r#"{"version":1,"projects":[{"alias":"C:\\private","providers":["claude"]}]}"#,
            r#"{"version":1,"projects":[{"alias":"Demo","providers":["invalid"]}]}"#,
            r#"{"version":1,"projects":[{"alias":"Demo","providers":["codex","codex"]}]}"#,
            r#"{"version":1,"projects":[{"alias":"Demo","providers":[]}]}"#,
        ] {
            assert!(decode_project_snapshot(bad.as_bytes()).is_err(), "{bad}");
        }
        let row = serde_json::json!({"alias":"Demo","providers":["codex"]});
        let excess =
            serde_json::to_vec(&serde_json::json!({"version":1,"projects":vec![row; 65]})).unwrap();
        assert!(decode_project_snapshot(&excess).is_err());
        assert!(decode_project_snapshot(&vec![b' '; MAX_WORKSPACE_SNAPSHOT_BYTES + 1]).is_err());
    }
}
