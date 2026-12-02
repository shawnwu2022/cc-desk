//! All eligible desktop scopes; the phone never supplies profile or project selectors.
use super::{CallerIdentity, NativeRuntime};
use crate::cli::{
    native_projection::{
        catalogue_history_source::RetainedHistory, service::admit_project, wire::ScopeTarget,
    },
    profiles::{error, Override},
    storage::WorkspaceDocument,
    types::{CliKind, SafeError, WireU64},
    workspace::RegisteredProject,
};
use cc_desk_remote_security::workspace_display::{
    project_display_rows, WorkspaceProjectRow, WorkspaceProvider,
};
use std::sync::Arc;

const PROJECT_BATCH: usize = 64;
const MAX_SCOPES: usize = 64;

pub(crate) struct ManagementPortfolio {
    workspace_revision: WireU64,
    pub(super) sources: Vec<Arc<RetainedHistory>>,
}

fn management_targets(
    document: &WorkspaceDocument,
    available: impl Fn(&RegisteredProject) -> bool,
) -> Result<Vec<ScopeTarget>, SafeError> {
    let projects = document
        .registered_projects
        .iter()
        .filter_map(|(id, project)| {
            (id == &project.project_id
                && project.host_id == "local"
                && !matches!(project.hidden, Override::Set(true))
                && available(project))
            .then(|| id.clone())
        })
        .collect::<Vec<_>>();
    let mut targets = Vec::new();
    for (id, profile) in &document.profiles {
        if id != &profile.id
            || !matches!(
                profile.cli,
                CliKind::Claude | CliKind::Codex | CliKind::Opencode
            )
        {
            continue;
        }
        for group in projects.chunks(PROJECT_BATCH) {
            if targets.len() == MAX_SCOPES {
                return Err(error("REMOTE_MANAGEMENT_PORTFOLIO_LIMIT"));
            }
            targets.push(ScopeTarget::Profile {
                profile_id: id.clone(),
                expected_profile_revision: profile.revision,
                project_ids: group.to_vec(),
            });
        }
    }
    Ok(targets)
}

impl NativeRuntime {
    /// Desktop-only until a distinct, opted-in mobile project capability is installed.
    #[allow(dead_code)]
    pub(crate) fn read_workbench_history_page(
        &self,
        caller: &CallerIdentity,
        portfolio: &ManagementPortfolio,
        locator: cc_desk_remote_security::session_catalogue::LiveCatalogueLocator,
        epoch: WireU64,
        offset: u32,
        original: Option<&crate::cli::run_registry::RunKey>,
        lock_cancelled: &dyn Fn() -> bool,
        check_pair: impl Fn() -> Result<(), SafeError>,
    ) -> Result<cc_desk_remote_security::workbench_history::TranscriptPage, SafeError> {
        use cc_desk_remote_security::workbench_history::{HistoryMessage, TranscriptPage};
        let check = || {
            check_pair()?;
            self.check_owner_management_portfolio(caller, portfolio)?;
            check_pair()
        };
        check()?;
        let mut sources = portfolio
            .sources
            .iter()
            .filter(|source| source.key() == locator.source);
        let source = sources
            .next()
            .ok_or_else(|| error("REMOTE_HISTORY_SELECTION_EXPIRED"))?;
        if sources.next().is_some() {
            return Err(error("REMOTE_HISTORY_SELECTION_EXPIRED"));
        }
        let (messages, has_more) = self.projections.read_workbench_transcript(
            caller,
            source,
            locator.physical,
            epoch,
            offset,
            original,
            lock_cancelled,
            check,
        )?;
        Ok(TranscriptPage {
            has_more,
            messages: messages
                .into_iter()
                .map(|(assistant, text, truncated)| HistoryMessage {
                    assistant,
                    text,
                    truncated,
                })
                .collect(),
        })
    }

    pub(crate) fn build_owner_workspace_display(
        &self,
        caller: &CallerIdentity,
        portfolio: &ManagementPortfolio,
        check_project_pair: impl Fn() -> Result<(), SafeError>,
    ) -> Result<Vec<WorkspaceProjectRow>, SafeError> {
        let check = || {
            check_project_pair()?;
            self.check_owner_management_portfolio(caller, portfolio)?;
            self.check_owner_catalogue_sources(caller, portfolio)?;
            check_project_pair()
        };
        check()?;
        let document = self.service.repository().read()?;
        if document.revision != portfolio.workspace_revision {
            return Err(error("REMOTE_MANAGEMENT_SCOPE_CHANGED"));
        }

        let mut projects = std::collections::BTreeMap::<&str, Vec<WorkspaceProvider>>::new();
        for retained in &portfolio.sources {
            let source = retained.source();
            let ScopeTarget::Profile { project_ids, .. } = &source.target else {
                return Err(error("REMOTE_MANAGEMENT_SCOPE_CHANGED"));
            };
            let provider = match source.cli {
                CliKind::Claude => WorkspaceProvider::Claude,
                CliKind::Codex => WorkspaceProvider::Codex,
                CliKind::Opencode => WorkspaceProvider::OpenCode,
                _ => return Err(error("REMOTE_MANAGEMENT_SCOPE_CHANGED")),
            };
            for id in project_ids {
                let providers = projects.entry(id.as_str()).or_default();
                if !providers.contains(&provider) {
                    providers.push(provider);
                }
            }
        }
        let aliases = projects.iter().map(|(&id, providers)| {
            let alias = match document
                .registered_projects
                .get(id)
                .map(|project| &project.alias)
            {
                Some(Override::Set(alias)) => alias.as_str(),
                _ => "",
            };
            (alias, providers.as_slice())
        });
        let rows =
            project_display_rows(aliases).map_err(|_| error("REMOTE_WORKSPACE_DISPLAY_LIMIT"))?;
        check()?;
        Ok(rows)
    }

    pub(crate) fn retain_owner_management_portfolio(
        &self,
        caller: &CallerIdentity,
        check_pair: impl Fn() -> Result<(), SafeError>,
    ) -> Result<ManagementPortfolio, SafeError> {
        self.binding()?.check_admitted(caller)?;
        let document = self.service.repository().read()?;
        let mut portfolio = ManagementPortfolio {
            workspace_revision: document.revision,
            sources: Vec::new(),
        };
        // 初筛不扩大授权；实际 scope 仍逐个项目重新验证注册目录和身份。
        for target in management_targets(&document, |project| admit_project(project).is_ok())? {
            check_pair()?;
            // Uninstalled or ambiguous history sources cannot become targets.
            // Do not broaden them to ambient/default history.
            if let Ok(source) = self.retain_owner_catalogue(caller, &target) {
                portfolio.sources.push(Arc::new(source));
            }
        }
        check_pair()?;
        self.check_owner_management_portfolio(caller, &portfolio)?;
        Ok(portfolio)
    }

    pub(crate) fn check_owner_management_portfolio(
        &self,
        caller: &CallerIdentity,
        portfolio: &ManagementPortfolio,
    ) -> Result<(), SafeError> {
        self.binding()?.check_admitted(caller)?;
        let repository = self.service.repository();
        #[cfg(all(windows, feature = "remote-observer"))]
        let revision = repository.read_verified_revision()?;
        #[cfg(not(all(windows, feature = "remote-observer")))]
        let revision = repository.read()?.revision;
        if revision != portfolio.workspace_revision {
            return Err(error("REMOTE_MANAGEMENT_SCOPE_CHANGED"));
        }
        Ok(())
    }
}

pub(crate) struct WorkbenchLaunchTarget {
    pub(crate) choice: cc_desk_remote_security::workbench_launch::LaunchChoice,
    project_id: String,
    profile_id: String,
    profile_revision: WireU64,
    cli: CliKind,
}

impl NativeRuntime {
    pub(crate) fn workbench_launch_choices(
        &self,
        caller: &CallerIdentity,
        portfolio: &ManagementPortfolio,
        current: &dyn Fn() -> Result<(), SafeError>,
    ) -> Result<Vec<WorkbenchLaunchTarget>, SafeError> {
        use crate::cli::profiles::Launcher;
        use cc_desk_remote_security::workspace_display::ProjectDisplayAlias;
        current()?;
        self.check_owner_management_portfolio(caller, portfolio)?;
        self.check_owner_catalogue_sources(caller, portfolio)?;
        let document = self.service.repository().read()?;
        if document.revision != portfolio.workspace_revision {
            return Err(error("REMOTE_MANAGEMENT_SCOPE_CHANGED"));
        }
        let mut exact = std::collections::BTreeSet::new();
        let mut rows = Vec::new();
        for retained in &portfolio.sources {
            current()?;
            let source = retained.source();
            let ScopeTarget::Profile {
                project_ids,
                profile_id,
                expected_profile_revision,
            } = &source.target
            else {
                return Err(error("REMOTE_MANAGEMENT_SCOPE_CHANGED"));
            };
            let profile = document
                .profiles
                .get(profile_id)
                .ok_or_else(|| error("REMOTE_MANAGEMENT_SCOPE_CHANGED"))?;
            if profile.revision != *expected_profile_revision || profile.cli != source.cli {
                return Err(error("REMOTE_MANAGEMENT_SCOPE_CHANGED"));
            }
            if !matches!(profile.launcher, Launcher::Native)
                || matches!(profile.skip_permissions, Override::Set(true))
                || matches!(&profile.default_args, Override::Set(args) if !args.is_empty())
            {
                continue;
            }
            let provider = match source.cli {
                CliKind::Claude => WorkspaceProvider::Claude,
                CliKind::Codex => WorkspaceProvider::Codex,
                CliKind::Opencode => WorkspaceProvider::OpenCode,
                _ => continue,
            };
            let Some(profile_alias) = ProjectDisplayAlias::from_explicit(&profile.name) else {
                continue;
            };
            for id in project_ids {
                let project = document
                    .registered_projects
                    .get(id)
                    .ok_or_else(|| error("REMOTE_MANAGEMENT_SCOPE_CHANGED"))?;
                let Override::Set(alias) = &project.alias else {
                    continue;
                };
                let Some(alias) = ProjectDisplayAlias::from_explicit(alias) else {
                    continue;
                };
                if project.host_id != "local"
                    || matches!(project.hidden, Override::Set(true))
                    || admit_project(project).is_err()
                    || !exact.insert((id.as_str(), profile_id.as_str()))
                {
                    continue;
                }
                rows.push(WorkbenchLaunchTarget {
                    choice: cc_desk_remote_security::workbench_launch::LaunchChoice {
                        reference: *uuid::Uuid::new_v4().as_bytes(),
                        project: alias.as_str().to_owned(),
                        provider,
                        profile: profile_alias.as_str().to_owned(),
                    },
                    project_id: id.clone(),
                    profile_id: profile_id.clone(),
                    profile_revision: profile.revision,
                    cli: source.cli,
                });
                if rows.len() > 96 {
                    return Err(error("REMOTE_WORKBENCH_LAUNCH_LIMIT"));
                }
            }
        }
        current()?;
        Ok(rows)
    }

    pub(crate) fn launch_workbench_session(
        &self,
        caller: &CallerIdentity,
        portfolio: &ManagementPortfolio,
        target: WorkbenchLaunchTarget,
        current: &dyn Fn() -> Result<(), SafeError>,
        reserve: &dyn Fn(crate::run_supervisor::NativeRunAdmission) -> bool,
    ) -> cc_desk_remote_security::workbench_launch::LaunchResult {
        use crate::cli::{
            output_route::OutputRoutes,
            profiles::Launcher,
            run_registry::LaunchPhase,
            types::{LaunchAction, LaunchRequest},
        };
        use cc_desk_remote_security::workbench_launch::LaunchResult;
        let target_current = || {
            current()?;
            self.check_owner_management_portfolio(caller, portfolio)?;
            self.check_owner_catalogue_sources(caller, portfolio)?;
            let document = self.service.repository().read()?;
            if document.revision != portfolio.workspace_revision {
                return Err(error("REMOTE_MANAGEMENT_SCOPE_CHANGED"));
            }
            let project = document
                .registered_projects
                .get(&target.project_id)
                .ok_or_else(|| error("REMOTE_LAUNCH_NOT_ALLOWED"))?;
            let profile = document
                .profiles
                .get(&target.profile_id)
                .ok_or_else(|| error("REMOTE_LAUNCH_NOT_ALLOWED"))?;
            if project.host_id != "local"
                || matches!(project.hidden, Override::Set(true))
                || profile.revision != target.profile_revision
                || profile.cli != target.cli
                || !matches!(profile.launcher, Launcher::Native)
            {
                return Err(error("REMOTE_LAUNCH_NOT_ALLOWED"));
            }
            admit_project(project)?;
            current()?;
            Ok::<_, SafeError>(project.selected_path.clone())
        };
        let Ok(path) = target_current() else {
            return LaunchResult::Denied;
        };
        let Some(path) = path.to_str() else {
            return LaunchResult::Denied;
        };
        let create = LaunchRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            tab_id: uuid::Uuid::new_v4().to_string(),
            run_id: uuid::Uuid::new_v4().to_string(),
            generation: 1,
            profile_id: target.profile_id.clone(),
            expected_profile_revision: target.profile_revision,
            cli: target.cli,
            launch_cwd: path.to_owned(),
            action: LaunchAction::New,
            extra_args: Vec::new(),
            cols: 100,
            rows: 30,
        };
        let guard = || {
            if target_current()?.to_str() != Some(path) {
                return Err(error("REMOTE_LAUNCH_NOT_ALLOWED"));
            }
            Ok(())
        };
        let sink = OutputRoutes::new(1);
        let disconnect = self.binding().ok();
        let selected_caller = caller.clone();
        match self.service.start_workbench_managed(
            caller,
            &create,
            |_| {
                sink.bind(
                    1,
                    Box::new(move || {
                        disconnect
                            .as_ref()
                            .ok_or_else(|| error("REMOTE_LAUNCH_NOT_ALLOWED"))?
                            .check_admitted(&selected_caller)
                    }),
                    || Ok(tauri::ipc::Channel::new(|_| Ok(()))),
                )
            },
            &self.owned_job_starts,
            &guard,
        ) {
            Ok(receipt) if receipt.phase == LaunchPhase::Running => {
                if guard().is_ok() {
                    if let (Some(supervisor), Ok(access)) =
                        (&self.supervisor, self.service.access(caller, &receipt.run))
                    {
                        if let Ok(run) = supervisor.admit_remote_run(access, &receipt.run) {
                            if reserve(run) {
                                return LaunchResult::WithController(target.choice.reference);
                            }
                        }
                    }
                }
                LaunchResult::Started
            }
            Err(err)
                if matches!(
                    err.code.as_str(),
                    "REMOTE_LAUNCH_NOT_ALLOWED"
                        | "REMOTE_LAUNCH_PROFILE_UNSAFE"
                        | "REMOTE_MANAGEMENT_SCOPE_CHANGED"
                        | "PROJECT_IDENTITY_CHANGED"
                        | "FORBIDDEN"
                ) =>
            {
                LaunchResult::Denied
            }
            _ => LaunchResult::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{
        profiles::{Override, Profile},
        workspace::RegisteredProject,
    };

    #[test]
    fn management_portfolio_authoritative_scope_covers_providers_and_excludes_hidden_or_remote() {
        let mut doc = WorkspaceDocument::default();
        for (id, cli) in [
            ("claude", CliKind::Claude),
            ("codex", CliKind::Codex),
            ("codex-alt", CliKind::Codex),
            ("opencode", CliKind::Opencode),
            ("agy", CliKind::Antigravity),
            ("shell", CliKind::Shell),
        ] {
            doc.profiles.insert(id.into(), Profile::new(id, cli));
        }
        for (id, host, hidden) in [
            ("visible", "local", Override::Inherit),
            ("unavailable", "local", Override::Inherit),
            ("hidden", "local", Override::Set(true)),
            ("remote", "other", Override::Inherit),
        ] {
            doc.registered_projects.insert(
                id.into(),
                RegisteredProject {
                    project_id: id.into(),
                    host_id: host.into(),
                    source_path_key: "fixture".into(),
                    selected_path: "unused".into(),
                    canonical_path: None,
                    alias: Override::Inherit,
                    pinned: Override::Inherit,
                    hidden,
                    extra: Default::default(),
                },
            );
        }
        let targets = management_targets(&doc, |p| p.project_id != "unavailable").unwrap();
        assert_eq!(targets.len(), 4);
        let mut actual = Vec::new();
        for target in targets {
            let ScopeTarget::Profile {
                profile_id,
                project_ids,
                ..
            } = target
            else {
                panic!()
            };
            assert_eq!(project_ids, ["visible"]);
            actual.push(profile_id);
        }
        assert_eq!(actual, ["claude", "codex", "codex-alt", "opencode"]);
    }

    #[test]
    fn management_portfolio_keeps_healthy_project_when_other_root_is_unavailable() {
        use crate::cli::native_projection::scoped_fs::Root;

        let parent = tempfile::tempdir().unwrap();
        let healthy = parent.path().join("healthy");
        std::fs::create_dir(&healthy).unwrap();
        let root = Root::open(&healthy).unwrap();
        let mut doc = WorkspaceDocument::default();
        doc.profiles
            .insert("claude".into(), Profile::new("claude", CliKind::Claude));
        let healthy_id = uuid::Uuid::new_v4().to_string();
        for (id, selected_path, source_path_key) in [
            (healthy_id.clone(), healthy.clone(), root.key().to_owned()),
            (
                uuid::Uuid::new_v4().to_string(),
                parent.path().join("missing"),
                root.key().to_owned(),
            ),
            (
                uuid::Uuid::new_v4().to_string(),
                healthy,
                "replaced-root".into(),
            ),
        ] {
            doc.registered_projects.insert(
                id.clone(),
                RegisteredProject {
                    project_id: id,
                    host_id: "local".into(),
                    source_path_key,
                    selected_path,
                    canonical_path: None,
                    alias: Override::Inherit,
                    pinned: Override::Inherit,
                    hidden: Override::Inherit,
                    extra: Default::default(),
                },
            );
        }

        let targets = management_targets(&doc, |project| admit_project(project).is_ok()).unwrap();
        let [ScopeTarget::Profile { project_ids, .. }] = targets.as_slice() else {
            panic!("Expected one healthy management scope");
        };
        assert_eq!(project_ids, &[healthy_id]);
    }
}
