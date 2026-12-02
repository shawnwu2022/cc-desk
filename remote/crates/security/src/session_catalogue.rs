//! Desktop-side read model for session lists. No wire decoder or action authority.
use std::collections::{BTreeMap, BTreeSet};

pub type OpaqueKey = [u8; 32];
pub const MAX_CATALOGUE_CANDIDATES: usize = 8192;
const MAX_TITLE_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ListMode {
    Sessions,
    Archived,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveEvidence {
    NotArchived,
    Archived,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayLifecycle {
    Open,
    Closed,
    History,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRow {
    /// Backend-only source approved for this desktop and paired device.
    pub source: OpaqueKey,
    /// Backend-only stable physical identity, for alias conflict detection.
    pub physical: OpaqueKey,
    pub archive: ArchiveEvidence,
    pub lifecycle: DisplayLifecycle,
    pub title: String,
    pub project_label: Option<String>,
    pub provider: Option<crate::workspace_display::WorkspaceProvider>,
    pub activity_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayRow {
    pub lifecycle: DisplayLifecycle,
    pub title: String,
}

/// Desktop-only locator. It is not a capability and is never serialized.
/// A controller must re-resolve the original owned run and check device authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LiveCatalogueLocator {
    pub source: OpaqueKey,
    pub physical: OpaqueKey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedCatalogueRow {
    pub display: DisplayRow,
    pub live_locator: Option<LiveCatalogueLocator>,
    pub history_locator: LiveCatalogueLocator,
    pub project_label: Option<String>,
    pub provider: Option<crate::workspace_display::WorkspaceProvider>,
    pub activity_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogueError {
    ReadBudget,
}

/// A bounded snapshot built only from sources already retained by the desktop.
/// Keep physical identity until all admitted batches have been considered.
#[derive(Default)]
pub struct OrdinaryPortfolio {
    admitted: BTreeSet<OpaqueKey>,
    rows: Vec<SourceRow>,
    received: usize,
    overflowed: bool,
}

impl OrdinaryPortfolio {
    pub fn push(&mut self, source: OpaqueKey, rows: Vec<SourceRow>) -> Result<(), CatalogueError> {
        self.received = self.received.saturating_add(rows.len());
        if self.received > MAX_CATALOGUE_CANDIDATES {
            self.overflowed = true;
            return Err(CatalogueError::ReadBudget);
        }
        let previous_len = self.rows.len();
        self.rows
            .extend(rows.into_iter().filter(|row| row.source == source));
        if self.rows.len() != previous_len {
            self.admitted.insert(source);
        }
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<DisplayRow>, CatalogueError> {
        if self.overflowed {
            return Err(CatalogueError::ReadBudget);
        }
        list(ListMode::Sessions, &self.admitted, &self.rows)
    }

    pub fn finish_retained(self) -> Result<Vec<RetainedCatalogueRow>, CatalogueError> {
        self.finish_retained_for(ListMode::Sessions)
    }

    pub fn finish_retained_for(
        &self,
        mode: ListMode,
    ) -> Result<Vec<RetainedCatalogueRow>, CatalogueError> {
        if self.overflowed {
            return Err(CatalogueError::ReadBudget);
        }
        let mut rows = project_rows(mode, &self.admitted, &self.rows, |row| {
            RetainedCatalogueRow {
                display: display(row),
                project_label: row.project_label.clone(),
                provider: row.provider,
                activity_ms: row.activity_ms,
                history_locator: LiveCatalogueLocator {
                    source: row.source,
                    physical: row.physical,
                },
                live_locator: (row.lifecycle == DisplayLifecycle::Open).then_some(
                    LiveCatalogueLocator {
                        source: row.source,
                        physical: row.physical,
                    },
                ),
            }
        })?;
        // Match the desktop's open-first rule. The available timestamp here
        // is provider activity, not the desktop's local last-opened time.
        rows.sort_by_key(|row| {
            (
                row.display.lifecycle != DisplayLifecycle::Open,
                std::cmp::Reverse(row.activity_ms),
            )
        });
        Ok(rows)
    }
}

/// A caller supplies fresh rows and source keys already admitted for the
/// exact paired device. This function cannot establish pairing or sign data.
/// Its output is a display projection, not a reusable control target.
pub fn list(
    mode: ListMode,
    admitted_sources: &BTreeSet<OpaqueKey>,
    rows: &[SourceRow],
) -> Result<Vec<DisplayRow>, CatalogueError> {
    project_rows(mode, admitted_sources, rows, display)
}

fn display(row: &SourceRow) -> DisplayRow {
    DisplayRow {
        lifecycle: row.lifecycle,
        title: row.title.clone(),
    }
}

fn project_rows<T>(
    mode: ListMode,
    admitted_sources: &BTreeSet<OpaqueKey>,
    rows: &[SourceRow],
    project: impl FnMut(&SourceRow) -> T,
) -> Result<Vec<T>, CatalogueError> {
    if rows.len() > MAX_CATALOGUE_CANDIDATES {
        return Err(CatalogueError::ReadBudget);
    }
    let mut seen = BTreeMap::<OpaqueKey, Option<&SourceRow>>::new();
    for row in rows
        .iter()
        .filter(|row| admitted_sources.contains(&row.source))
    {
        // Detect collisions before filtering archive state. A profile alias
        // must not mask a contradictory or indeterminate provider result.
        seen.entry(row.physical)
            .and_modify(|slot| *slot = None)
            .or_insert(Some(row));
    }
    let wanted = match mode {
        ListMode::Sessions => ArchiveEvidence::NotArchived,
        ListMode::Archived => ArchiveEvidence::Archived,
    };
    Ok(seen
        .into_values()
        .flatten()
        .filter(|row| row.archive == wanted)
        // An apparently live archived row is contradictory.
        .filter(|row| mode != ListMode::Archived || row.lifecycle != DisplayLifecycle::Open)
        .filter(|row| title_safe(&row.title))
        .map(project)
        .collect())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn valid_display_row(mode: ListMode, row: &DisplayRow) -> bool {
    valid_display_fields(mode, row.lifecycle, &row.title)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn valid_display_fields(
    mode: ListMode,
    lifecycle: DisplayLifecycle,
    title: &str,
) -> bool {
    title_safe(title) && (mode != ListMode::Archived || lifecycle != DisplayLifecycle::Open)
}

/// Fit a title already selected for this audience to the display budget. Never use
/// this to decide what information is eligible for sharing.
pub fn fit_explicit_title(mut title: String) -> String {
    const ELLIPSIS: &str = "…";
    if title.len() > MAX_TITLE_BYTES && !title.chars().any(char::is_control) {
        let mut end = MAX_TITLE_BYTES - ELLIPSIS.len();
        while !title.is_char_boundary(end) {
            end -= 1;
        }
        title.truncate(end);
        if !title.trim().is_empty() {
            title.push_str(ELLIPSIS);
        }
    }
    title
}

fn title_safe(title: &str) -> bool {
    title.len() <= MAX_TITLE_BYTES
        && !title.trim().is_empty()
        && !title.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(
        source: u8,
        physical: u8,
        archive: ArchiveEvidence,
        lifecycle: DisplayLifecycle,
        title: &str,
    ) -> SourceRow {
        SourceRow {
            source: [source; 32],
            physical: [physical; 32],
            archive,
            lifecycle,
            title: title.into(),
            project_label: None,
            provider: None,
            activity_ms: None,
        }
    }

    #[test]
    fn workbench_recent_order_preserves_metadata_without_altering_legacy_wire() {
        use crate::workspace_display::WorkspaceProvider;
        use ArchiveEvidence::NotArchived;
        use DisplayLifecycle::History;
        let mut first = item(1, 1, NotArchived, History, "old");
        let mut fresh = item(1, 2, NotArchived, History, "new");
        first.activity_ms = Some(1);
        fresh.activity_ms = Some(2);
        fresh.provider = Some(WorkspaceProvider::Codex);
        fresh.project_label = Some("Example".into());
        let rows = [first, fresh];
        let legacy = list(ListMode::Sessions, &BTreeSet::from([[1; 32]]), &rows).unwrap();
        assert_eq!(legacy[0].title, "old");
        assert_eq!(
            serde_json::to_value(&legacy[1]).unwrap(),
            serde_json::json!({"title":"new", "lifecycle":"history"})
        );
        let mut scope = OrdinaryPortfolio::default();
        scope.push([1; 32], rows.to_vec()).unwrap();
        let recent = scope.finish_retained().unwrap();
        assert_eq!(recent[0].display.title, "new");
        assert_eq!(recent[0].provider, Some(WorkspaceProvider::Codex));
        assert_eq!(recent[0].project_label.as_deref(), Some("Example"));
    }

    #[test]
    fn workbench_lists_open_before_newer_history_without_changing_legacy_order() {
        use ArchiveEvidence::NotArchived;
        use DisplayLifecycle::{Closed, History, Open};
        let mut closed = item(1, 1, NotArchived, Closed, "recent closed");
        let mut old_open = item(1, 2, NotArchived, Open, "older open");
        let mut new_open = item(1, 3, NotArchived, Open, "newer open");
        let mut history = item(1, 4, NotArchived, History, "recent history");
        closed.activity_ms = Some(100);
        old_open.activity_ms = Some(10);
        new_open.activity_ms = Some(20);
        history.activity_ms = Some(200);
        let rows = vec![closed, old_open, new_open, history];
        let legacy = list(ListMode::Sessions, &BTreeSet::from([[1; 32]]), &rows).unwrap();
        assert_eq!(legacy[0].title, "recent closed");
        let mut scope = OrdinaryPortfolio::default();
        scope.push([1; 32], rows).unwrap();
        let workbench = scope.finish_retained().unwrap();
        assert_eq!(
            workbench
                .iter()
                .map(|row| row.display.title.as_str())
                .collect::<Vec<_>>(),
            [
                "newer open",
                "older open",
                "recent history",
                "recent closed"
            ]
        );
    }

    #[test]
    fn explicit_title_stays_visible_when_a_multibyte_character_crosses_the_wire_limit() {
        let short = "项目例会".to_owned();
        assert_eq!(fit_explicit_title(short.clone()), short);
        let boundary = "x".repeat(MAX_TITLE_BYTES);
        assert_eq!(fit_explicit_title(boundary.clone()), boundary);
        let long = "汉".repeat(86);
        let bounded = fit_explicit_title(long);
        assert!(title_safe(&bounded));
        assert_eq!(bounded, format!("{}…", "汉".repeat(84)));
    }

    #[test]
    fn ordinary_listing_contains_open_and_closed_but_never_archived() {
        use ArchiveEvidence::*;
        use DisplayLifecycle::*;
        let rows = [
            item(1, 1, NotArchived, Open, "open"),
            item(1, 2, NotArchived, Closed, "closed"),
            item(1, 3, Archived, Closed, "archived"),
            item(1, 4, Unknown, History, "unknown"),
            item(2, 5, NotArchived, Open, "other device"),
        ];
        let allowed = BTreeSet::from([[1; 32]]);
        for (mode, expected) in [
            (ListMode::Sessions, vec!["open", "closed"]),
            (ListMode::Archived, vec!["archived"]),
        ] {
            let result = list(mode, &allowed, &rows).unwrap();
            assert_eq!(
                result
                    .iter()
                    .map(|row| row.title.as_str())
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[test]
    fn retained_catalogue_preserves_exact_live_identity_without_treating_shared_titles_as_ids() {
        use ArchiveEvidence::*;
        use DisplayLifecycle::*;
        let mut inventory = OrdinaryPortfolio::default();
        inventory
            .push(
                [1; 32],
                vec![
                    item(1, 1, NotArchived, Open, "Same title"),
                    item(1, 2, NotArchived, Open, "Same title"),
                    item(1, 3, NotArchived, Closed, "Closed"),
                    item(1, 4, NotArchived, History, "History"),
                    item(1, 5, NotArchived, Open, "Ambiguous"),
                    item(1, 6, Archived, Open, "Archived"),
                    item(2, 8, NotArchived, Open, "Outside scope"),
                ],
            )
            .unwrap();
        inventory
            .push([2; 32], vec![item(2, 5, Unknown, History, "Conflict")])
            .unwrap();
        let shown = inventory.finish_retained().unwrap();
        assert_eq!(shown.len(), 4);
        assert_eq!(shown[0].display.title, shown[1].display.title);
        assert_eq!(
            shown[0].live_locator,
            Some(LiveCatalogueLocator {
                source: [1; 32],
                physical: [1; 32]
            })
        );
        assert_eq!(
            shown[1].live_locator,
            Some(LiveCatalogueLocator {
                source: [1; 32],
                physical: [2; 32]
            })
        );
        assert_eq!(shown[2].live_locator, None);
        assert_eq!(shown[3].live_locator, None);
        // The old client representation retains only display data and grants no action.
        let wire = serde_json::to_value(&shown[0].display).unwrap();
        assert_eq!(
            wire,
            serde_json::json!({"lifecycle":"open","title":"Same title"})
        );
    }

    #[test]
    fn duplicate_identity_and_contradictory_live_archive_are_hidden() {
        use ArchiveEvidence::*;
        use DisplayLifecycle::*;
        let rows = [
            item(1, 1, NotArchived, Closed, "seems visible"),
            item(2, 1, Unknown, History, "ambiguous alias"),
            item(1, 2, Archived, Open, "contradiction"),
            item(1, 3, Archived, Closed, "visible archive"),
        ];
        let allowed = BTreeSet::from([[1; 32], [2; 32]]);
        assert!(
            list(ListMode::Sessions, &allowed, &rows)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            list(ListMode::Archived, &allowed, &rows).unwrap()[0].title,
            "visible archive"
        );
    }

    #[test]
    fn ordinary_portfolio_applies_archive_evidence_after_combining_scopes() {
        use ArchiveEvidence::*;
        use DisplayLifecycle::*;
        let mut portfolio = OrdinaryPortfolio::default();
        portfolio
            .push(
                [1; 32],
                vec![
                    item(1, 1, NotArchived, Open, "open"),
                    item(1, 3, NotArchived, Closed, "unresolved alias"),
                ],
            )
            .unwrap();
        portfolio
            .push(
                [2; 32],
                vec![
                    item(2, 2, NotArchived, Closed, "closed"),
                    item(2, 3, Unknown, History, "ambiguous"),
                    item(2, 4, Archived, Closed, "archived"),
                    item(9, 5, NotArchived, Open, "outside scope"),
                ],
            )
            .unwrap();
        assert_eq!(
            portfolio.finish().unwrap(),
            [
                DisplayRow {
                    lifecycle: Open,
                    title: "open".into()
                },
                DisplayRow {
                    lifecycle: Closed,
                    title: "closed".into()
                },
            ]
        );
    }

    #[test]
    fn ordinary_portfolio_bounds_total_candidates_across_scopes() {
        let mut portfolio = OrdinaryPortfolio::default();
        portfolio
            .push(
                [1; 32],
                vec![
                    item(
                        1,
                        1,
                        ArchiveEvidence::NotArchived,
                        DisplayLifecycle::Closed,
                        "row"
                    );
                    MAX_CATALOGUE_CANDIDATES
                ],
            )
            .unwrap();
        assert_eq!(
            portfolio.push(
                [2; 32],
                vec![item(
                    2,
                    2,
                    ArchiveEvidence::NotArchived,
                    DisplayLifecycle::Open,
                    "last"
                )]
            ),
            Err(CatalogueError::ReadBudget)
        );
        assert_eq!(portfolio.finish(), Err(CatalogueError::ReadBudget));
    }

    #[test]
    fn bounds_and_untrusted_display_data_do_not_fall_back_to_other_data() {
        let scope = BTreeSet::from([[1; 32]]);
        let a = item(
            1,
            1,
            ArchiveEvidence::NotArchived,
            DisplayLifecycle::History,
            "\u{1b}[2J",
        );
        assert!(
            list(ListMode::Sessions, &scope, std::slice::from_ref(&a))
                .unwrap()
                .is_empty()
        );
        let too_many = vec![a; MAX_CATALOGUE_CANDIDATES + 1];
        assert_eq!(
            list(ListMode::Sessions, &scope, &too_many),
            Err(CatalogueError::ReadBudget)
        );
    }
}
