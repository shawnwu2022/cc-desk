//! Backend-only capabilities. Public SourceRef values are references, not permissions.
use super::scoped_fs::{ReadResult, Root};
use super::wire::{
    ProjectionResult, ReadRequest, ResourceItem, ResourceKind, ScopeTarget, SourceBasis, SourceRef,
};
use crate::cli::types::{CliKind, SafeError, WireU64};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Owner {
    pub instance: String,
    pub window: String,
    pub epoch: WireU64,
}
/// 一次观察覆盖的已注册项目。项目集合仍逐个 admission；空集合 = root-wide 观察。
pub(crate) struct AdmittedProject {
    pub(crate) id: String,
    pub(crate) root: Root,
    pub(crate) paths: Vec<PathBuf>,
}
pub(crate) struct Grant {
    pub owner: Owner,
    pub cli: CliKind,
    pub profile_id: String,
    pub profile_revision: WireU64,
    pub target: ScopeTarget,
    pub basis: SourceBasis,
    pub root: Root,
    pub projects: Vec<AdmittedProject>,
    pub user_config: Option<Root>,
    pub check: Arc<dyn Fn() -> ReadResult<()> + Send + Sync>,
}

struct Scope {
    grant: Grant,
    source: SourceRef,
    history_generation: std::sync::atomic::AtomicU64,
    retired: std::sync::atomic::AtomicBool,
    archive_hints: std::sync::Mutex<std::collections::BTreeMap<String, (String, String)>>,
}
pub(crate) struct SessionAuthority {
    scope: Arc<Scope>,
    pub(crate) native_id: String,
    pub(crate) cwd: String,
    pub(crate) archived: bool,
    pub(crate) observation: String,
    config_observation: Vec<u8>,
    rollout_observation: Option<String>,
    delete_containers: Vec<Root>,
    claude_file: Option<super::scoped_fs::PinnedTranscript>,
}
pub(crate) type RenameAuthority = SessionAuthority;
impl SessionAuthority {
    #[cfg(windows)]
    pub(crate) fn prepare_recycle_target(
        &mut self,
        scope: &crate::cli::native_recycle::Scope,
    ) -> Result<crate::cli::native_recycle::Target, SafeError> {
        self.verify_claude(None)?;
        if self.root_key() != scope.root.key() {
            return Err(safe("SCOPE_STALE"));
        }
        let relative = self
            .claude_file
            .as_ref()
            .ok_or_else(|| safe("RECYCLE_UNSUPPORTED"))?
            .relative_path()
            .to_owned();
        let target = crate::cli::native_recycle::prepare_target(
            scope,
            &relative,
            &self.native_id,
            &self.cwd,
        )?;
        self.verify_claude(None)?;
        // 释放只读观察句柄后，由操作重新取得独占原件并比较先前的文件身份。
        drop(self.claude_file.take());
        self.current()?;
        Ok(target)
    }

    pub(crate) fn pin_archive_containers(mut self) -> Result<Self, SafeError> {
        self.delete_containers = self
            .scope
            .grant
            .root
            .pin_archive_containers()
            .map_err(safe)?;
        self.current()?;
        Ok(self)
    }
    pub(crate) fn pin_delete_containers(mut self) -> Result<Self, SafeError> {
        self.delete_containers = self
            .scope
            .grant
            .root
            .pin_delete_containers()
            .map_err(safe)?;
        self.current()?;
        Ok(self)
    }
    pub(crate) fn check_delete_startup(&self, value: &serde_json::Value) -> Result<(), SafeError> {
        self.current()?;
        let path = value["codexHome"]
            .as_str()
            .ok_or_else(|| safe("DELETE_SOURCE_UNAVAILABLE"))?;
        let actual = super::scoped_fs::Root::open(std::path::Path::new(path)).map_err(safe)?;
        if actual.key() != self.scope.grant.root.key() {
            return Err(safe("DELETE_SOURCE_UNAVAILABLE"));
        }
        self.current()
    }
    pub(crate) fn check_delete_thread(&self, thread: &serde_json::Value) -> Result<(), SafeError> {
        self.check_thread_path(thread, false)?;
        let mut budget = super::scoped_fs::Budget::new(super::scoped_fs::Limits::default());
        let config = self
            .scope
            .grant
            .root
            .read(std::path::Path::new("config.toml"), &mut budget)
            .map_err(safe)?
            .unwrap_or_default();
        if config != self.config_observation {
            return Err(safe("DELETE_PREVIEW_CHANGED"));
        }
        let path = thread["path"]
            .as_str()
            .ok_or_else(|| safe("DELETE_SOURCE_UNAVAILABLE"))?;
        let relative = self
            .scope
            .grant
            .root
            .descendant(std::path::Path::new(path))
            .map_err(safe)?;
        if !relative.starts_with("archived_sessions/") {
            return Err(safe("DELETE_ROOT_NOT_ARCHIVED"));
        }
        if let Some(expected) = &self.rollout_observation {
            let observed = self
                .scope
                .grant
                .root
                .codex_delete_observation(&self.native_id, &self.cwd, self.archived, &mut budget)
                .map_err(safe)?;
            if &observed != expected {
                return Err(safe("DELETE_PREVIEW_CHANGED"));
            }
        }
        // 全内容扫描可能较慢，返回前重新核对配置与来源授权。
        let final_config = self
            .scope
            .grant
            .root
            .read(std::path::Path::new("config.toml"), &mut budget)
            .map_err(safe)?
            .unwrap_or_default();
        if final_config != self.config_observation {
            return Err(safe("DELETE_PREVIEW_CHANGED"));
        }
        self.current()
    }
    pub(crate) fn prepare_claude(&self) -> Result<super::scoped_fs::PrivateTranscript, SafeError> {
        self.verify_claude(None)?;
        self.scope
            .grant
            .root
            .private_transcript(
                self.claude_file
                    .as_ref()
                    .ok_or_else(|| safe("NATIVE_RENAME_UNSUPPORTED"))?,
                &self.native_id,
            )
            .map_err(safe)
    }
    pub(crate) fn verify_claude(&self, title: Option<&str>) -> Result<(), SafeError> {
        self.current()?;
        let file = self
            .claude_file
            .as_ref()
            .ok_or_else(|| safe("NATIVE_RENAME_UNSUPPORTED"))?;
        file.current(&self.scope.grant.root).map_err(safe)?;
        file.verify(&self.native_id, &self.cwd, title)
            .map_err(safe)?;
        self.current()
    }
    pub(crate) fn root_path(&self) -> &std::path::Path {
        self.scope.grant.root.selected_path()
    }
    pub(crate) fn root_key(&self) -> &str {
        self.scope.grant.root.key()
    }
    pub(crate) fn verify_opencode_source(&self) -> Result<(), SafeError> {
        self.current()?;
        let root = &self.scope.grant.root;
        let file = root.sqlite_filename();
        if !root
            .sqlite_file_present(std::path::Path::new(file))
            .map_err(safe)?
        {
            return Err(safe("SESSION_NOT_FOUND"));
        }
        for suffix in ["-wal", "-shm"] {
            root.sqlite_file_present(std::path::Path::new(&format!("{file}{suffix}")))
                .map_err(safe)?;
        }
        self.current()
    }
    pub(crate) fn current(&self) -> Result<(), SafeError> {
        for container in &self.delete_containers {
            container.current().map_err(safe)?;
        }
        if self
            .scope
            .retired
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(safe("SCOPE_REVOKED"));
        }
        self.scope.grant.current().map_err(safe)?;
        if self
            .scope
            .retired
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(safe("SCOPE_REVOKED"));
        }
        Ok(())
    }
    pub(crate) fn check_archived_thread(
        &self,
        thread: &serde_json::Value,
    ) -> Result<(), SafeError> {
        self.check_thread(thread)?;
        let path = thread["path"]
            .as_str()
            .ok_or_else(|| safe("ARCHIVE_VERIFICATION_FAILED"))?;
        let relative = self
            .scope
            .grant
            .root
            .descendant(std::path::Path::new(path))
            .map_err(safe)?;
        if !relative.starts_with("archived_sessions/") {
            return Err(safe("ARCHIVE_VERIFICATION_FAILED"));
        }
        self.current()
    }
    pub(crate) fn check_thread(&self, thread: &serde_json::Value) -> Result<(), SafeError> {
        self.check_thread_path(thread, true)
    }
    fn check_thread_path(
        &self,
        thread: &serde_json::Value,
        compressed_fallback: bool,
    ) -> Result<(), SafeError> {
        self.current()?;
        // Codex 的 SQLite cwd 可是 Windows 规范路径，而 rollout 保留原注册拼法。
        // 只采用 scope 已按目录身份核验的同一项目别名，不解析原生返回的任意路径。
        let cwd_matches = thread["cwd"].as_str().is_some_and(|cwd| {
            if cwd == self.cwd {
                return true;
            }
            #[cfg(windows)]
            {
                self.scope.grant.projects.iter().any(|project| {
                    project
                        .paths
                        .iter()
                        .any(|path| path == std::path::Path::new(&self.cwd))
                        && project
                            .paths
                            .iter()
                            .any(|path| path == std::path::Path::new(cwd))
                })
            }
            #[cfg(not(windows))]
            {
                false
            }
        });
        if thread["id"].as_str() != Some(self.native_id.as_str()) || !cwd_matches {
            return Err(safe("SESSION_ORIGIN_AMBIGUOUS"));
        }
        let path = thread["path"]
            .as_str()
            .ok_or_else(|| safe("SESSION_ORIGIN_AMBIGUOUS"))?;
        let relative = self
            .scope
            .grant
            .root
            .descendant(std::path::Path::new(path))
            .map_err(safe)?;
        let mut budget = super::scoped_fs::Budget::new(super::scoped_fs::Limits::default());
        let header = self
            .scope
            .grant
            .root
            .history_header(std::path::Path::new(&relative), &mut budget)
            .map_err(safe)?;
        // Codex 0.167 对压缩历史返回逻辑路径；仅明确缺失时尝试精确同名压缩文件，
        // 仍复用原 held Root 与读取预算，其他读取错误不得触发回退。
        let header = if header.is_none() && compressed_fallback && relative.ends_with(".jsonl") {
            self.scope
                .grant
                .root
                .history_header(
                    std::path::Path::new(&format!("{relative}.zst")),
                    &mut budget,
                )
                .map_err(safe)?
        } else {
            header
        };
        let (bytes, _) = header.ok_or_else(|| safe("SESSION_NOT_FOUND"))?;
        let metadata = bytes
            .split(|byte| *byte == b'\n')
            .filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
            .find(|row| row["type"] == "session_meta")
            .ok_or_else(|| safe("SESSION_ORIGIN_AMBIGUOUS"))?;
        if metadata["payload"]["id"].as_str() != Some(self.native_id.as_str())
            || metadata["payload"]["cwd"].as_str() != Some(self.cwd.as_str())
        {
            return Err(safe("SESSION_ORIGIN_AMBIGUOUS"));
        }
        self.current()
    }
}
// Only consecutive History pages retain an observation. This is never a
// cross-request freshness cache or additional filesystem authority.
struct HistorySnapshot {
    source: SourceRef,
    request_epoch: WireU64,
    observed_at: WireU64,
    created: std::time::Instant,
    generation: u64,
    retained_bytes: usize,
    items: Vec<ResourceItem>,
    metadata_incomplete: Option<bool>,
    read_failures: Vec<&'static str>,
}
const HISTORY_SNAPSHOT_TOTAL_BYTES: usize = 64 * 1024 * 1024;
const HISTORY_SNAPSHOT_BYTES: usize = 32 * 1024 * 1024;
const HISTORY_SNAPSHOT_TTL: std::time::Duration = std::time::Duration::from_secs(5);

struct State {
    next_epoch: u64,
    scopes: std::collections::BTreeMap<String, Arc<Scope>>,
}
/// A background read owns its continuation and cannot retire desktop pages.
pub(super) struct BackgroundHistory<'a> {
    generation: std::sync::atomic::AtomicU64,
    pages: std::sync::Mutex<Vec<Arc<HistorySnapshot>>>,
    cancelled: &'a dyn Fn() -> bool,
}

impl<'a> BackgroundHistory<'a> {
    #[cfg(any(test, all(windows, feature = "remote-observer")))]
    pub(super) fn new(cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            generation: Default::default(),
            pages: Default::default(),
            cancelled,
        }
    }
}

pub(crate) struct ScopeRegistry {
    state: std::sync::Mutex<State>,
    capacity: usize,
    reading: std::sync::atomic::AtomicUsize,
    history_pages: std::sync::Mutex<Vec<Arc<HistorySnapshot>>>,
}
impl Grant {
    fn current(&self) -> ReadResult<()> {
        (self.check)()?;
        self.root.current()?;
        for project in &self.projects {
            project.root.current()?;
        }
        if let Some(root) = &self.user_config {
            root.current()?;
        }
        Ok(())
    }
    fn same(&self, other: &Self) -> bool {
        self.same_basis(other)
            && self.target == other.target
            && self.projects.len() == other.projects.len()
            && self
                .projects
                .iter()
                .zip(other.projects.iter())
                .all(|(mine, theirs)| {
                    mine.id == theirs.id
                        && mine.root.key() == theirs.root.key()
                        && mine.paths == theirs.paths
                })
    }
    fn same_basis(&self, other: &Self) -> bool {
        self.owner == other.owner
            && self.cli == other.cli
            && self.profile_id == other.profile_id
            && self.profile_revision == other.profile_revision
            && self.basis == other.basis
            && self.root.key() == other.root.key()
            && self.user_config.as_ref().map(Root::key) == other.user_config.as_ref().map(Root::key)
    }
    // 同一授权来源的完整项目扩展替换旧子集；在途读取仍持有原 scope，不扩大其权限。
    fn supersedes(&self, other: &Self) -> bool {
        let (
            ScopeTarget::Profile {
                profile_id: mine_profile,
                expected_profile_revision: mine_revision,
                project_ids: mine,
            },
            ScopeTarget::Profile {
                profile_id: previous_profile,
                expected_profile_revision: previous_revision,
                project_ids: theirs,
            },
        ) = (&self.target, &other.target)
        else {
            return false;
        };
        self.same_basis(other)
            && mine_profile == previous_profile
            && mine_revision == previous_revision
            && !theirs.is_empty()
            && !mine.is_empty()
            && self.projects.len() == mine.len()
            && other.projects.len() == theirs.len()
            && theirs.iter().all(|id| mine.contains(id))
            && other.projects.iter().all(|previous| {
                self.projects.iter().any(|current| {
                    current.id == previous.id
                        && current.root.key() == previous.root.key()
                        && current.paths == previous.paths
                })
            })
    }
}
impl ScopeRegistry {
    #[cfg(windows)]
    pub(crate) fn recycle_scope(
        &self,
        owner: &Owner,
        source: &SourceRef,
    ) -> Result<crate::cli::native_recycle::Scope, SafeError> {
        self.check_source(owner, source)?;
        if source.cli != CliKind::Claude || matches!(source.target, ScopeTarget::Run { .. }) {
            return Err(safe("RECYCLE_UNSUPPORTED"));
        }
        let scope = self
            .state
            .lock()
            .map_err(|_| safe("SCOPE_UNAVAILABLE"))?
            .scopes
            .get(&source.scope_id)
            .cloned()
            .ok_or_else(|| safe("SCOPE_UNKNOWN"))?;
        if scope.grant.projects.is_empty() {
            return Err(safe("FORBIDDEN"));
        }
        let root = scope.grant.root.clone_source().map_err(safe)?;
        let project_paths = scope
            .grant
            .projects
            .iter()
            .flat_map(|p| p.paths.iter().cloned())
            .collect();
        let check = Arc::new(move || {
            if scope.retired.load(std::sync::atomic::Ordering::Acquire) {
                return Err(safe("SCOPE_REVOKED"));
            }
            scope.grant.current().map_err(safe)
        });
        Ok(crate::cli::native_recycle::Scope {
            root,
            project_paths,
            check,
        })
    }

    pub(crate) fn check_source(&self, owner: &Owner, source: &SourceRef) -> Result<(), SafeError> {
        let scope = self
            .state
            .lock()
            .map_err(|_| safe("SCOPE_UNAVAILABLE"))?
            .scopes
            .get(&source.scope_id)
            .cloned()
            .ok_or_else(|| safe("SCOPE_UNKNOWN"))?;
        if &scope.grant.owner != owner {
            return Err(safe("FORBIDDEN"));
        }
        if &scope.source != source {
            return Err(safe("SCOPE_STALE"));
        }
        scope.grant.current().map_err(safe)
    }
    pub(crate) fn authorize_rename(
        &self,
        owner: &Owner,
        source: &SourceRef,
        key: &str,
    ) -> Result<RenameAuthority, SafeError> {
        self.authorize_session_inner(owner, source, key, false)
    }
    // A displayed row supplies only a launch locator, never write authority.
    // archive_metadata must still verify the native thread and its held-root
    // session_meta immediately before dispatching thread/archive.
    pub(crate) fn locate_archive(
        &self,
        owner: &Owner,
        source: &SourceRef,
        key: &str,
    ) -> Result<SessionAuthority, SafeError> {
        self.check_source(owner, source)?;
        let scope = self
            .state
            .lock()
            .map_err(|_| safe("SCOPE_UNAVAILABLE"))?
            .scopes
            .get(&source.scope_id)
            .cloned()
            .ok_or_else(|| safe("SCOPE_UNKNOWN"))?;
        if source.cli == CliKind::Codex && !matches!(source.target, ScopeTarget::Run { .. }) {
            let hint = scope
                .archive_hints
                .lock()
                .map_err(|_| safe("SCOPE_UNAVAILABLE"))?
                .get(key)
                .cloned();
            if let Some((native_id, cwd)) = hint {
                let authority = SessionAuthority {
                    scope,
                    native_id,
                    cwd,
                    archived: false,
                    observation: String::new(),
                    config_observation: Vec::new(),
                    rollout_observation: None,
                    delete_containers: Vec::new(),
                    claude_file: None,
                };
                authority.current()?;
                return Ok(authority);
            }
        }
        self.authorize_rename(owner, source, key)
    }
    pub(crate) fn retire_archive_hint(&self, source: &SourceRef, key: &str) {
        if let Ok(state) = self.state.lock() {
            if let Some(scope) = state.scopes.get(&source.scope_id) {
                if let Ok(mut hints) = scope.archive_hints.lock() {
                    hints.remove(key);
                }
            }
        }
    }
    #[cfg(windows)]
    pub(crate) fn authorize_opencode_archive(
        &self,
        owner: &Owner,
        source: &SourceRef,
        key: &str,
    ) -> Result<(SessionAuthority, crate::cli::opencode_archive::PinnedSource), SafeError> {
        let scope = self
            .state
            .lock()
            .map_err(|_| safe("SCOPE_UNAVAILABLE"))?
            .scopes
            .get(&source.scope_id)
            .cloned()
            .ok_or_else(|| safe("SCOPE_UNKNOWN"))?;
        if &scope.grant.owner != owner {
            return Err(safe("FORBIDDEN"));
        }
        if &scope.source != source {
            return Err(safe("SCOPE_STALE"));
        }
        if scope.grant.cli != CliKind::Opencode
            || matches!(scope.grant.target, ScopeTarget::Run { .. })
        {
            return Err(safe("OPENCODE_ARCHIVE_UNSUPPORTED"));
        }
        scope.grant.current().map_err(safe)?;
        // 在 catalog 读取身份前持有主库及侧车，消除读快照与 native 写入之间的同名换库窗口。
        let pinned = crate::cli::opencode_archive::PinnedSource::open(
            scope.grant.root.selected_path(),
            scope.grant.root.sqlite_filename(),
        )?;
        let authority = self.authorize_session(owner, source, key)?;
        pinned.verify()?;
        authority.current()?;
        Ok((authority, pinned))
    }
    pub(crate) fn authorize_session(
        &self,
        owner: &Owner,
        source: &SourceRef,
        key: &str,
    ) -> Result<SessionAuthority, SafeError> {
        self.authorize_session_inner(owner, source, key, true)
    }
    // 同一空闲冻结内的 Unknown 目标共享一次新鲜观察，不复用历史缓存作为变更授权。
    pub(crate) fn authorize_archive_observation(
        &self,
        owner: &Owner,
        source: &SourceRef,
        keys: &[String],
    ) -> Result<Vec<Result<SessionAuthority, SafeError>>, SafeError> {
        if source.cli != CliKind::Codex
            || source.basis != SourceBasis::ConfiguredProfile
            || keys.is_empty()
            || keys.len() > 4096
        {
            return Err(safe("INVALID_REQUEST"));
        }
        self.authorize_sessions_inner(
            owner,
            source,
            &keys.iter().map(String::as_str).collect::<Vec<_>>(),
            false,
        )
    }
    fn authorize_session_inner(
        &self,
        owner: &Owner,
        source: &SourceRef,
        key: &str,
        track_mutations: bool,
    ) -> Result<RenameAuthority, SafeError> {
        self.authorize_sessions_inner(owner, source, &[key], track_mutations)?
            .pop()
            .ok_or_else(|| safe("SESSION_NOT_FOUND"))?
    }
    fn authorize_sessions_inner(
        &self,
        owner: &Owner,
        source: &SourceRef,
        keys: &[&str],
        track_mutations: bool,
    ) -> Result<Vec<Result<SessionAuthority, SafeError>>, SafeError> {
        let scope = self
            .state
            .lock()
            .map_err(|_| safe("SCOPE_UNAVAILABLE"))?
            .scopes
            .get(&source.scope_id)
            .cloned()
            .ok_or_else(|| safe("SCOPE_UNKNOWN"))?;
        if &scope.grant.owner != owner {
            return Err(safe("FORBIDDEN"));
        }
        if &scope.source != source {
            return Err(safe("SCOPE_STALE"));
        }
        scope.grant.current().map_err(safe)?;
        if matches!(source.target, ScopeTarget::Run { .. }) {
            return Err(safe("SESSION_IDENTITY_UNKNOWN"));
        }
        if matches!(source.cli, CliKind::Shell | CliKind::Antigravity) {
            return Err(safe("NATIVE_RENAME_UNSUPPORTED"));
        }
        let g = &scope.grant;
        if g.projects.is_empty() {
            return Err(safe("FORBIDDEN"));
        }
        use std::sync::atomic::Ordering;
        self.reading
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                (count < 2).then_some(count + 1)
            })
            .map_err(|_| safe("SOURCE_BUSY"))?;
        struct Permit<'a>(&'a std::sync::atomic::AtomicUsize);
        impl Drop for Permit<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let _permit = Permit(&self.reading);
        let projects: Vec<_> = g
            .projects
            .iter()
            .map(|p| super::catalog::ProjectRef {
                id: &p.id,
                root: &p.root,
                paths: &p.paths,
            })
            .collect();
        let catalog = super::catalog::Catalog {
            cli: g.cli,
            root: &g.root,
            projects: &projects,
            user_config: g.user_config.as_ref(),
            check: g.check.as_ref(),
        };
        let mut budget = super::scoped_fs::Budget::new(super::scoped_fs::Limits::default());
        if track_mutations {
            budget.track_mutations();
        }
        let items = super::catalog::read(
            &catalog,
            &super::catalog::Options {
                kind: ResourceKind::History,
                query: None,
                session_id: None,
            },
            &mut budget,
        )
        .map_err(safe)?;
        use sha2::Digest;
        let mut digest = sha2::Sha256::new();
        digest.update(serde_json::to_vec(&items).map_err(|_| safe("SOURCE_INVALID"))?);
        digest.update(budget.mutation_fingerprint());
        let config_observation = if track_mutations && g.cli == CliKind::Codex {
            g.root
                .read(std::path::Path::new("config.toml"), &mut budget)
                .map_err(safe)?
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        digest.update(&config_observation);
        let observation = format!("{:x}", digest.finalize());
        let mut candidates = std::collections::BTreeMap::<&str, Option<&ResourceItem>>::new();
        for item in &items {
            if let ResourceItem::Session {
                session_key,
                project_id: Some(project),
                cwd: Some(_),
                ..
            } = item
            {
                if g.projects.iter().any(|p| &p.id == project) {
                    candidates
                        .entry(session_key)
                        .and_modify(|value| *value = None)
                        .or_insert(Some(item));
                }
            }
        }
        let results = keys
            .iter()
            .map(|key| -> Result<SessionAuthority, SafeError> {
                budget.checkpoint().map_err(safe)?;
                let mut observation = observation.clone();
                let item = candidates
                    .get(*key)
                    .ok_or_else(|| safe("SESSION_NOT_FOUND"))?
                    .ok_or_else(|| safe("SESSION_ORIGIN_AMBIGUOUS"))?;
                let ResourceItem::Session {
                    native_session_id,
                    cwd: Some(cwd),
                    archived,
                    ..
                } = item
                else {
                    return Err(safe("SESSION_ORIGIN_AMBIGUOUS"));
                };
                let (native_id, cwd, archived) =
                    (native_session_id.clone(), cwd.clone(), *archived);
                let record_observation =
                    serde_json::to_vec(item).map_err(|_| safe("SOURCE_INVALID"))?;
                if if source.cli == CliKind::Opencode {
                    budget.history_metadata_incomplete()
                } else {
                    budget.rename_target_may_be_omitted(&native_id)
                } {
                    return Err(safe("SESSION_ORIGIN_AMBIGUOUS"));
                }
                let valid_id = if source.cli == CliKind::Opencode {
                    native_id.starts_with("ses_")
                        && native_id.len() <= 256
                        && native_id
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                } else {
                    uuid::Uuid::parse_str(&native_id).is_ok()
                };
                if !valid_id {
                    return Err(safe("SESSION_ORIGIN_AMBIGUOUS"));
                }
                let rollout_observation = if track_mutations && source.cli == CliKind::Codex {
                    let fingerprint = g
                        .root
                        .codex_delete_observation(&native_id, &cwd, archived, &mut budget)
                        .map_err(safe)?;
                    let mut digest = sha2::Sha256::new();
                    digest.update(
                        serde_json::to_vec(&(&native_id, &cwd, archived, &fingerprint))
                            .map_err(|_| safe("SOURCE_INVALID"))?,
                    );
                    digest.update(&record_observation);
                    digest.update(&config_observation);
                    observation = format!("{:x}", digest.finalize());
                    Some(fingerprint)
                } else {
                    None
                };
                let claude_file = if source.cli == CliKind::Claude {
                    let file = g.root.find_transcript(&native_id).map_err(safe)?;
                    file.verify(&native_id, &cwd, None).map_err(safe)?;
                    Some(file)
                } else {
                    None
                };
                Ok(SessionAuthority {
                    delete_containers: Vec::new(),
                    observation,
                    config_observation: config_observation.clone(),
                    rollout_observation,
                    archived,
                    scope: scope.clone(),
                    native_id,
                    cwd,
                    claude_file,
                })
            })
            .collect();
        // 所有逐目标结果发布前仍作完整授权复核，任何撤销丢弃整次观察。
        self.check_source(owner, source)?;
        Ok(results)
    }
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            state: std::sync::Mutex::new(State {
                next_epoch: 0,
                scopes: Default::default(),
            }),
            capacity: capacity.clamp(1, 256),
            reading: Default::default(),
            history_pages: Default::default(),
        }
    }
    pub(crate) fn register(&self, grant: Grant) -> Result<SourceRef, SafeError> {
        grant.target.validate()?;
        grant.current().map_err(safe)?;
        // Filesystem/authorization work and handle destruction must not hold the global map lock.
        let candidates: Vec<_> = self
            .state
            .lock()
            .map_err(|_| safe("SCOPE_UNAVAILABLE"))?
            .scopes
            .values()
            .cloned()
            .collect();
        let invalid: Vec<_> = candidates
            .iter()
            .filter(|s| {
                s.grant.current().is_err() || (!s.grant.same(&grant) && grant.supersedes(&s.grant))
            })
            .cloned()
            .collect();
        let (selected, retired) = {
            let mut state = self.state.lock().map_err(|_| safe("SCOPE_UNAVAILABLE"))?;
            let mut retired = vec![];
            for candidate in invalid {
                if state
                    .scopes
                    .get(&candidate.source.scope_id)
                    .is_some_and(|s| Arc::ptr_eq(s, &candidate))
                {
                    if let Some(scope) = state.scopes.remove(&candidate.source.scope_id) {
                        scope
                            .retired
                            .store(true, std::sync::atomic::Ordering::Release);
                        retired.push(scope);
                    }
                }
            }
            if let Some(scope) = state.scopes.values().find(|s| s.grant.same(&grant)) {
                (Ok(scope.clone()), retired)
            } else if state.scopes.len() >= self.capacity {
                (Err(safe("SCOPE_CAPACITY")), retired)
            } else {
                let epoch = state
                    .next_epoch
                    .checked_add(1)
                    .ok_or_else(|| safe("SCOPE_EPOCH_EXHAUSTED"))?;
                let source = SourceRef {
                    scope_id: format!("scope-{epoch}"),
                    instance_id: grant.owner.instance.clone(),
                    cli: grant.cli,
                    source_root_key: grant.root.key().into(),
                    identity_epoch: WireU64::parse(&epoch.to_string())?,
                    profile_id: grant.profile_id.clone(),
                    profile_revision: grant.profile_revision,
                    target: grant.target.clone(),
                    basis: grant.basis,
                };
                // Use the same strict wire checks as readers; a backend bug must not mint unusable authority.
                ReadRequest {
                    source: source.clone(),
                    resource_kind: super::wire::ResourceKind::History,
                    request_epoch: WireU64::parse("0")?,
                    query: None,
                    session_id: None,
                    limit: 1,
                    offset: 0,
                }
                .validate()?;
                let scope = Arc::new(Scope {
                    grant,
                    source,
                    history_generation: Default::default(),
                    retired: Default::default(),
                    archive_hints: Default::default(),
                });
                state.next_epoch = epoch;
                state
                    .scopes
                    .insert(scope.source.scope_id.clone(), scope.clone());
                (Ok(scope), retired)
            }
        };
        drop(retired);
        let selected = selected?;
        selected.grant.current().map_err(safe)?;
        Ok(selected.source.clone())
    }
    pub(crate) fn read(
        &self,
        owner: &Owner,
        request: &ReadRequest,
    ) -> Result<ProjectionResult, SafeError> {
        self.read_projection(owner, request, None, None)
    }

    #[cfg(any(test, all(windows, feature = "remote-observer")))]
    pub(super) fn read_background_history(
        &self,
        owner: &Owner,
        request: &ReadRequest,
        receipt: &BackgroundHistory<'_>,
    ) -> Result<ProjectionResult, SafeError> {
        if request.resource_kind != ResourceKind::History {
            return Err(safe("FORBIDDEN"));
        }
        self.read_projection(owner, request, Some(receipt), None)
    }

    #[cfg(all(windows, feature = "remote-observer"))]
    pub(super) fn read_workbench_messages(
        &self,
        owner: &Owner,
        request: &ReadRequest,
        verified_key: &str,
    ) -> Result<ProjectionResult, SafeError> {
        if request.resource_kind != ResourceKind::Messages {
            return Err(safe("FORBIDDEN"));
        }
        let native_id = request
            .session_id
            .as_deref()
            .ok_or_else(|| safe("REMOTE_HISTORY_SOURCE_CHANGED"))?;
        self.read_projection(owner, request, None, Some((native_id, verified_key)))
    }

    fn read_projection(
        &self,
        owner: &Owner,
        request: &ReadRequest,
        background: Option<&BackgroundHistory<'_>>,
        workbench_identity: Option<(&str, &str)>,
    ) -> Result<ProjectionResult, SafeError> {
        use super::wire::ProjectionState;
        use std::sync::atomic::Ordering;
        request.validate()?;
        let scope = self
            .state
            .lock()
            .map_err(|_| safe("SCOPE_UNAVAILABLE"))?
            .scopes
            .get(&request.source.scope_id)
            .cloned()
            .ok_or_else(|| safe("SCOPE_UNKNOWN"))?;
        if &scope.grant.owner != owner {
            return Err(safe("FORBIDDEN"));
        }
        if scope.source != request.source {
            return Err(safe("SCOPE_STALE"));
        }
        let (generation_counter, history_pages) = match background {
            Some(receipt) => (&receipt.generation, &receipt.pages),
            None => (&scope.history_generation, &self.history_pages),
        };
        // Never let background reads occupy both slots. Desktop reads keep their existing limit.
        let read_limit = if background.is_some() { 1 } else { 2 };
        self.reading
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                if n < read_limit {
                    Some(n + 1)
                } else {
                    None
                }
            })
            .map_err(|_| {
                safe(if background.is_some() {
                    "SOURCE_BACKGROUND_BUSY"
                } else {
                    "SOURCE_BUSY"
                })
            })?;
        struct Permit<'a>(&'a std::sync::atomic::AtomicUsize);
        impl Drop for Permit<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let _permit = Permit(&self.reading);
        let g = &scope.grant;
        let check = || {
            if background.is_some_and(|receipt| (receipt.cancelled)()) {
                return Err("SOURCE_CANCELLED");
            }
            (g.check)()
        };
        let history_generation = if request.resource_kind == ResourceKind::History {
            Some(if request.offset == 0 {
                generation_counter
                    .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |value| {
                        value.checked_add(1)
                    })
                    .map_err(|_| safe("SCOPE_EPOCH_EXHAUSTED"))?
                    + 1
            } else {
                generation_counter.load(Ordering::SeqCst)
            })
        } else {
            None
        };
        // Claim the generation before any possibly blocking authority check.
        check().map_err(safe)?;
        let continuation = if request.resource_kind == ResourceKind::History && request.offset != 0
        {
            let pages = history_pages
                .lock()
                .map_err(|_| safe("SCOPE_UNAVAILABLE"))?;
            pages
                .iter()
                .find(|page| {
                    page.source == request.source
                        && page.request_epoch == request.request_epoch
                        && page.created.elapsed() <= HISTORY_SNAPSHOT_TTL
                        && Some(page.generation) == history_generation
                })
                .cloned()
        } else {
            None
        };
        let mut fresh_snapshot = None;
        let mut response_generation = history_generation;
        let mut response = if let Some(snapshot) = continuation {
            // The grant and each held root are rechecked even for cached bytes.
            // Its original observation time is retained, never made fresh here.
            response_generation = Some(snapshot.generation);
            match g.current() {
                Ok(()) => history_page(&snapshot, request),
                Err("FORBIDDEN" | "SCOPE_REVOKED") => return Err(safe("SCOPE_REVOKED")),
                Err(code) => unavailable(&scope.source, request, code)?,
            }
        } else if request.resource_kind == ResourceKind::History && request.offset != 0 {
            unavailable(&scope.source, request, "SOURCE_SNAPSHOT_EXPIRED")?
        } else {
            if request.resource_kind == ResourceKind::History {
                // An explicit offset-zero load always scans anew, including reuse
                // of the same epoch. Retire any older receipt for this scope.
                retire_history_pages(
                    history_pages,
                    &scope.source,
                    generation_counter,
                    history_generation.unwrap(),
                )?;
            }
            let project_refs: Vec<super::catalog::ProjectRef<'_>> = g
                .projects
                .iter()
                .map(|project| super::catalog::ProjectRef {
                    id: &project.id,
                    root: &project.root,
                    paths: &project.paths,
                })
                .collect();
            let catalog = super::catalog::Catalog {
                cli: g.cli,
                root: &g.root,
                projects: &project_refs,
                user_config: g.user_config.as_ref(),
                check: &check,
            };
            let mut budget = super::scoped_fs::Budget::new(super::scoped_fs::Limits::default())
                .for_catalogue_inventory(background.is_some());
            let result = super::catalog::read(
                &catalog,
                &super::catalog::Options {
                    kind: request.resource_kind,
                    query: request.query.as_deref(),
                    session_id: request.session_id.as_deref(),
                },
                &mut budget,
            );
            // Authority errors never become successfully authorized empty sources.
            check().map_err(safe)?;
            let result = result.and_then(|items| {
                g.current()?;
                Ok(items)
            });
            match result {
                Ok(mut items) => {
                    if let Some((native_id, verified_key)) = workbench_identity {
                        retain_workbench_messages(&mut items, native_id, verified_key)?;
                    }
                    let mut snapshot = HistorySnapshot {
                        source: scope.source.clone(),
                        request_epoch: request.request_epoch,
                        observed_at: observed_at()?,
                        created: std::time::Instant::now(),
                        generation: history_generation.unwrap_or(0),
                        retained_bytes: 0,
                        items,
                        metadata_incomplete: (request.resource_kind == ResourceKind::History
                            && budget.history_metadata_incomplete())
                        .then_some(true),
                        read_failures: if request.resource_kind == ResourceKind::History {
                            budget.history_read_failures()
                        } else {
                            vec![]
                        },
                    };
                    snapshot.retained_bytes =
                        history_snapshot_bytes(&snapshot.items, snapshot.items.capacity())
                            .saturating_add(std::mem::size_of::<HistorySnapshot>())
                            .saturating_add(source_heap_bytes(&snapshot.source))
                            .saturating_add(
                                snapshot.read_failures.capacity() * std::mem::size_of::<&str>(),
                            );
                    let snapshot = Arc::new(snapshot);
                    let page = history_page(&snapshot, request);
                    if request.resource_kind == ResourceKind::History && page.has_more {
                        // Account retained heap allocations, not only one IPC page.
                        // The original read/entry caps remain independently enforced.
                        if snapshot.retained_bytes > HISTORY_SNAPSHOT_BYTES {
                            unavailable(&scope.source, request, "SOURCE_RESPONSE_TOO_LARGE")?
                        } else {
                            fresh_snapshot = Some(snapshot);
                            page
                        }
                    } else {
                        page
                    }
                }
                Err("FORBIDDEN" | "SCOPE_REVOKED") => return Err(safe("SCOPE_REVOKED")),
                Err(code) => unavailable(&scope.source, request, code)?,
            }
        };
        // Bound encoded IPC, not just input file bytes; JSON escaping can multiply size.
        let encoded = serde_json::to_vec(&response).map_err(|_| safe("SOURCE_INVALID"))?;
        if encoded.len() > 2 * 1024 * 1024 {
            response.state = ProjectionState::Unavailable;
            response.reason = Some("SOURCE_RESPONSE_TOO_LARGE".into());
            response.items.clear();
            response.has_more = false;
            response.history_metadata_incomplete = None;
            response.history_read_failures.clear();
        }
        check().map_err(safe)?;
        if response.state == ProjectionState::Ready {
            if let Err(code) = g.current() {
                return Err(safe(code));
            }
        }
        if response_generation
            .is_some_and(|generation| generation != generation_counter.load(Ordering::SeqCst))
        {
            // A late older scan cannot publish or replace the newer load's receipt.
            return unavailable(&scope.source, request, "SOURCE_CHANGED");
        }
        if background.is_none()
            && response.state == ProjectionState::Ready
            && request.resource_kind == ResourceKind::History
            && scope.source.cli == CliKind::Codex
            && scope.source.basis == SourceBasis::ConfiguredProfile
        {
            let mut hints = scope
                .archive_hints
                .lock()
                .map_err(|_| safe("SCOPE_UNAVAILABLE"))?;
            if response_generation
                .is_some_and(|generation| generation != generation_counter.load(Ordering::SeqCst))
            {
                return unavailable(&scope.source, request, "SOURCE_CHANGED");
            }
            if request.offset == 0 {
                hints.clear();
            }
            let mut hint_bytes: usize = hints
                .iter()
                .map(|(key, (id, cwd))| key.len() + id.len() + cwd.len() + 128)
                .sum();
            for item in &response.items {
                if let ResourceItem::Session {
                    session_key,
                    native_session_id,
                    cwd: Some(cwd),
                    project_id: Some(project),
                    archived: false,
                    ..
                } = item
                {
                    let bytes = session_key.len() + native_session_id.len() + cwd.len() + 128;
                    if hints.len() < 512
                        && hint_bytes + bytes <= 128 * 1024
                        && uuid::Uuid::parse_str(native_session_id).is_ok()
                        && scope.grant.projects.iter().any(|p| {
                            &p.id == project
                                && p.paths.iter().any(|path| path == std::path::Path::new(cwd))
                        })
                    {
                        hints.insert(
                            session_key.clone(),
                            (native_session_id.clone(), cwd.clone()),
                        );
                        hint_bytes += bytes;
                    }
                }
            }
        }
        if response.state == ProjectionState::Ready && response.has_more {
            if let Some(snapshot) = fresh_snapshot {
                let mut pages = history_pages
                    .lock()
                    .map_err(|_| safe("SCOPE_UNAVAILABLE"))?;
                if snapshot.generation != generation_counter.load(Ordering::SeqCst) {
                    return unavailable(&scope.source, request, "SOURCE_CHANGED");
                }
                pages.retain(|page| {
                    page.created.elapsed() <= HISTORY_SNAPSHOT_TTL && page.source != snapshot.source
                });
                let mut retained = pages.iter().fold(0usize, |size, page| {
                    size.saturating_add(page.retained_bytes)
                });
                while pages.len() >= self.capacity
                    || retained.saturating_add(snapshot.retained_bytes)
                        > HISTORY_SNAPSHOT_TOTAL_BYTES
                {
                    let evicted = pages.remove(0);
                    retained = retained.saturating_sub(evicted.retained_bytes);
                }
                pages.push(snapshot);
            }
        } else if request.resource_kind == ResourceKind::History {
            history_pages
                .lock()
                .map_err(|_| safe("SCOPE_UNAVAILABLE"))?
                .retain(|page| {
                    page.source != request.source
                        || page.request_epoch != request.request_epoch
                        || response_generation.is_none_or(|generation| page.generation > generation)
                });
        }
        Ok(response)
    }
}
fn retire_history_pages(
    pages: &std::sync::Mutex<Vec<Arc<HistorySnapshot>>>,
    source: &SourceRef,
    counter: &std::sync::atomic::AtomicU64,
    generation: u64,
) -> Result<(), SafeError> {
    let mut pages = pages.lock().map_err(|_| safe("SCOPE_UNAVAILABLE"))?;
    if generation != counter.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(safe("SOURCE_CHANGED"));
    }
    pages.retain(|page| &page.source != source || page.generation > generation);
    Ok(())
}

fn source_heap_bytes(source: &SourceRef) -> usize {
    let base = [
        source.scope_id.capacity(),
        source.instance_id.capacity(),
        source.source_root_key.capacity(),
        source.profile_id.capacity(),
    ]
    .into_iter()
    .fold(0usize, usize::saturating_add);
    match &source.target {
        ScopeTarget::Profile {
            profile_id,
            project_ids,
            ..
        } => base
            .saturating_add(profile_id.capacity())
            .saturating_add(project_ids.iter().map(String::capacity).sum()),
        ScopeTarget::Run { run_id, .. } => base.saturating_add(run_id.capacity()),
    }
}
fn observed_at() -> Result<WireU64, SafeError> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| safe("CLOCK_UNAVAILABLE"))?
        .as_millis();
    WireU64::parse(&now.to_string())
}
fn unavailable(
    source: &SourceRef,
    request: &ReadRequest,
    code: &str,
) -> Result<ProjectionResult, SafeError> {
    Ok(ProjectionResult {
        source: source.clone(),
        resource_kind: request.resource_kind,
        request_epoch: request.request_epoch,
        observed_at: observed_at()?,
        state: super::wire::ProjectionState::Unavailable,
        reason: Some(code.into()),
        items: vec![],
        has_more: false,
        history_metadata_incomplete: None,
        history_read_failures: vec![],
    })
}
pub(super) fn workbench_message_visible(role: &str, text: &str) -> bool {
    role == "assistant"
        || (role == "user"
            && !["<local-command-caveat>", "<local-command-stdout>"]
                .iter()
                .any(|prefix| text.trim_start().starts_with(prefix)))
}

fn retain_workbench_messages(
    items: &mut Vec<ResourceItem>,
    native_id: &str,
    verified_key: &str,
) -> Result<(), SafeError> {
    if items.iter().any(|item| {
        !matches!(item, ResourceItem::Message { session_key, native_session_id, .. }
            if native_session_id == native_id && session_key == verified_key)
    }) {
        return Err(safe("REMOTE_HISTORY_SOURCE_CHANGED"));
    }
    items.retain(|item| {
        matches!(item, ResourceItem::Message { role, text, .. }
        if workbench_message_visible(role, text))
    });
    Ok(())
}

fn history_page(snapshot: &HistorySnapshot, request: &ReadRequest) -> ProjectionResult {
    let end = (request.offset as usize).saturating_add(request.limit as usize);
    ProjectionResult {
        source: snapshot.source.clone(),
        resource_kind: request.resource_kind,
        request_epoch: snapshot.request_epoch,
        observed_at: snapshot.observed_at,
        state: super::wire::ProjectionState::Ready,
        reason: None,
        items: snapshot
            .items
            .iter()
            .skip(request.offset as usize)
            .take(request.limit as usize)
            .cloned()
            .collect(),
        has_more: snapshot.items.len() > end,
        history_metadata_incomplete: snapshot.metadata_incomplete,
        history_read_failures: snapshot.read_failures.clone(),
    }
}
fn history_snapshot_bytes(items: &[ResourceItem], capacity: usize) -> usize {
    items.iter().fold(
        capacity.saturating_mul(std::mem::size_of::<ResourceItem>()),
        |size, item| {
            let ResourceItem::Session {
                session_key,
                native_session_id,
                project_id,
                title,
                cwd,
                updated_at,
                created_at,
                opencode_archive,
                ..
            } = item
            else {
                return usize::MAX;
            };
            [
                session_key.capacity(),
                native_session_id.capacity(),
                project_id.as_ref().map_or(0, String::capacity),
                title.capacity(),
                cwd.as_ref().map_or(0, String::capacity),
                updated_at.as_ref().map_or(0, String::capacity),
                created_at.as_ref().map_or(0, String::capacity),
                opencode_archive
                    .as_ref()
                    .map_or(0, |(_, key)| key.capacity()),
            ]
            .into_iter()
            .fold(size, usize::saturating_add)
        },
    )
}

fn safe(code: &str) -> SafeError {
    SafeError {
        code: code.into(),
        field: None,
        index: None,
        retryable: false,
    }
}
#[cfg(test)]
#[path = "../../tests/native_cli_projection_registry.rs"]
mod tests;
