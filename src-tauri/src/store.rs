//! Store 模块
//! Claude Code 原生数据读取

use crate::session_name_index::{
    FileStamp, IndexedResult, SessionNameIndexStore, SessionNameResolver,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 项目信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub path: String,
    pub name: String,
    pub last_session_id: Option<String>,
    pub last_cost: Option<f64>,
    #[serde(rename = "lastDuration")]
    pub last_duration: Option<u64>,
}

/// 会话信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub name: String,
    #[serde(rename = "projectPath")]
    pub project_path: String,
    #[serde(rename = "lastActiveAt")]
    pub last_active_at: u64,
}

/// 会话详情
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDetails {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub name: String,
    #[serde(rename = "messageCount")]
    pub message_count: usize,
    #[serde(rename = "totalTokens")]
    pub total_tokens: Option<u64>,
    #[serde(rename = "totalCost")]
    pub total_cost: Option<f64>,
    #[serde(rename = "createdAt")]
    pub created_at: Option<u64>,
    #[serde(rename = "lastActiveAt")]
    pub last_active_at: u64,
}

/// 应用配置
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    #[serde(rename = "shortcutBindings")]
    pub shortcut_bindings: Option<HashMap<String, Option<String>>>,
    #[serde(rename = "defaultContinue")]
    pub default_continue: Option<bool>,
    #[serde(rename = "defaultSkipPermissions")]
    pub default_skip_permissions: Option<bool>,
    #[serde(rename = "defaultCustomArgs")]
    pub default_custom_args: Option<String>,
    pub theme: Option<String>,
    #[serde(rename = "guiThemeMode")]
    pub gui_theme_mode: Option<String>,
    #[serde(rename = "guiDensity")]
    pub gui_density: Option<String>,
    #[serde(rename = "sidebarWidth")]
    pub sidebar_width: Option<u16>,
    #[serde(rename = "startupDestination")]
    pub startup_destination: Option<String>,
    #[serde(rename = "defaultNewCli")]
    pub default_new_cli: Option<String>,
    #[serde(rename = "terminalTheme")]
    pub terminal_theme: Option<String>,
    #[serde(rename = "fontSize")]
    pub font_size: Option<u16>,
    #[serde(rename = "terminalFontFamily")]
    pub terminal_font_family: Option<String>,
    #[serde(rename = "terminalLineHeight")]
    pub terminal_line_height: Option<f64>,
    #[serde(rename = "terminalCursorStyle")]
    pub terminal_cursor_style: Option<String>,
    #[serde(rename = "terminalCursorBlink")]
    pub terminal_cursor_blink: Option<bool>,
    #[serde(rename = "webglRenderer")]
    pub webgl_renderer: Option<bool>,
    #[serde(rename = "autoConnectIde")]
    pub auto_connect_ide: Option<bool>,
    #[serde(rename = "hiddenProjects")]
    pub hidden_projects: Option<Vec<String>>,
    #[serde(rename = "lastOpenedProject")]
    pub last_opened_project: Option<String>,
    #[serde(rename = "windowSize")]
    pub window_size: Option<WindowSize>,
    #[serde(rename = "claudePath")]
    pub claude_path: Option<String>,
    #[serde(rename = "gitBashPath")]
    pub git_bash_path: Option<String>,
    #[serde(rename = "claudeEnvVars")]
    pub claude_env_vars: Option<std::collections::HashMap<String, String>>,
    #[serde(rename = "updaterProxy")]
    pub updater_proxy: Option<String>,
    #[serde(rename = "updaterChannel")]
    pub updater_channel: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
}

/// 默认 Claude 选项
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DefaultClaudeOptions {
    #[serde(rename = "continue")]
    pub continue_opt: Option<bool>,
    pub resume: Option<String>,
    #[serde(rename = "skipPermissions")]
    pub skip_permissions: Option<bool>,
    #[serde(rename = "customArgs")]
    pub custom_args: Option<String>,
}

/// 配置来源
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigSource {
    #[serde(rename = "type")]
    pub source_type: String,
    pub label: String,
    pub path: Option<String>,
}

/// 基本配置项
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BasicConfigItem {
    pub model: Option<String>,
    pub theme: Option<String>,
    #[serde(rename = "editorMode")]
    pub editor_mode: Option<String>,
    #[serde(rename = "autoConnectIde")]
    pub auto_connect_ide: Option<bool>,
    pub permissions: Option<PermissionsConfig>,
    pub env: Option<serde_json::Value>,
    pub source: ConfigSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionsConfig {
    pub allow: Option<Vec<String>>,
    pub deny: Option<Vec<String>>,
}

/// MCP 服务器配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerItem {
    pub name: String,
    #[serde(rename = "type")]
    pub server_type: Option<String>,
    pub command: Option<String>,
    pub args: Option<Vec<String>>,
    pub env: Option<serde_json::Value>,
    pub url: Option<String>,
    pub source: ConfigSource,
}

/// Skill 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillItem {
    pub name: String,
    pub description: Option<String>,
    pub path: String,
    pub source: ConfigSource,
}

/// Agent 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentItem {
    pub name: String,
    pub description: Option<String>,
    pub path: String,
    pub source: ConfigSource,
}

/// Hook 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookItem {
    pub event: String,
    pub matcher: Option<String>,
    pub command: Option<String>,
    #[serde(rename = "hookType")]
    pub hook_type: Option<String>,
    pub source: ConfigSource,
}

/// 项目配置结果
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectConfig {
    pub basic: Vec<BasicConfigItem>,
    pub mcp: Vec<McpServerItem>,
    pub skills: Vec<SkillItem>,
    pub agents: Vec<AgentItem>,
    pub hooks: Vec<HookItem>,
}

/// 真实项目路径 → Claude 项目目录列表的缓存
/// 同一 real_path 可能对应多个 Claude 项目目录（如编码规则变更后新旧目录共存）
pub(crate) type ProjectPathMapping = HashMap<String, Vec<PathBuf>>;

pub(crate) struct HomeProjectScan {
    pub(crate) projects: Vec<Project>,
    pub(crate) mapping: ProjectPathMapping,
}

// Derived mappings are partitioned by physical root identity and selected path.
// Bound the retained cache; eviction only costs a rescan, never drops user data.
const MAX_MAPPING_PARTITIONS: usize = 64;
static PROJECT_PATH_MAPPINGS: Mutex<BTreeMap<String, Option<ProjectPathMapping>>> =
    Mutex::new(BTreeMap::new());

// ==================== 辅助函数 ====================

/// 获取 Claude 配置目录
pub(crate) fn get_claude_dir() -> Result<PathBuf> {
    dirs::home_dir()
        .map(|h| h.join(".claude"))
        .context("Home directory not found")
}

/// serde 默认值=true（用于 enabled 字段向后兼容）
fn default_true() -> bool {
    true
}

/// 获取 GUI 配置目录
fn get_gui_config_dir() -> Result<PathBuf> {
    #[cfg(all(test, windows))]
    if crate::version_history::windows::files::projects_fixture::active() {
        anyhow::bail!("ambient GUI root disabled in isolated worker");
    }
    dirs::home_dir()
        .map(|h| h.join(".cc-box"))
        .context("Home directory not found")
}

/// 获取 GUI 配置文件路径
fn get_gui_config_path() -> Result<PathBuf> {
    get_gui_config_dir().map(|d| d.join("config.json"))
}

/// 获取 projects 状态文件路径（置顶项目 + 会话存档，独立于 config.json）
fn get_projects_state_path() -> Result<PathBuf> {
    get_gui_config_dir().map(|d| d.join("projects.json"))
}

/// 扫描 projects_root 构建真实路径到项目目录的映射(容错版,生产用):
/// 单目录/单文件 IO 错误跳过该目录,不让整体失败——局部损坏不影响其余项目的历史展示。
pub(crate) fn build_project_path_mapping_at(projects_root: &Path) -> ProjectPathMapping {
    let mut mapping = ProjectPathMapping::new();
    if !projects_root.exists() {
        return mapping;
    }
    if let Ok(entries) = fs::read_dir(projects_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if let Some(real_path) = extract_project_path_from_jsonl(&path) {
                mapping.entry(real_path).or_default().push(path);
            }
        }
    }
    mapping
}

/// 扫描 projects_root 构建映射(严格版,仅删除路径用):任何 IO 错误传播为 Err——
/// 宁可拒绝删除,不可静默漏目录后误清标记(「文件未删标记已清」假成功)。
/// 生产扫描禁止用此函数:任一目录损坏会让普通历史整体退化空映射。
pub(crate) fn build_project_path_mapping_strict_at(
    projects_root: &Path,
) -> Result<ProjectPathMapping> {
    let mut mapping = ProjectPathMapping::new();
    // try_exists 区分「真不存在」(Ok(false) → 空映射,合法:全新机器)与「metadata/权限错误」
    // (Err → 传播;exists() 会把错误折叠成 false,误当不存在走清标记收敛)
    match projects_root.try_exists() {
        Ok(true) => {}
        Ok(false) => return Ok(mapping),
        Err(e) => return Err(anyhow::anyhow!("check {}: {e}", projects_root.display())),
    }
    let entries = fs::read_dir(projects_root)
        .with_context(|| format!("Failed to read {}", projects_root.display()))?;
    for entry in entries {
        // 单条目读取失败 → 整体 Err(删除路径宁可不执行,不可静默漏目录后误清标记)
        let entry = entry?;
        let path = entry.path();
        // file_type() 来自 readdir 数据(不额外打 metadata),错误同样传播而非折叠成「非目录」
        let file_type = entry.file_type().with_context(|| {
            format!("file_type {}: {}", path.display(), projects_root.display())
        })?;
        if !file_type.is_dir() {
            continue;
        }
        if let Some(real_path) = extract_project_path_from_jsonl_strict(&path)? {
            mapping.entry(real_path).or_default().push(path);
        }
    }
    Ok(mapping)
}

/// 扫描 ~/.claude/projects/ 建映射(生产入口,容错版:局部损坏只跳过该目录,
/// delete 路径不经此函数——它直接调 strict 版本并传播错误)。
fn build_project_path_mapping() -> ProjectPathMapping {
    match claude_projects_root() {
        Ok(root) => build_project_path_mapping_at(&root),
        Err(_) => HashMap::new(),
    }
}

/// Claude projects 根目录路径。
pub(crate) fn claude_projects_root() -> Result<PathBuf> {
    get_claude_dir().map(|d| d.join("projects"))
}

pub(crate) fn with_project_path_mapping<T>(
    f: impl FnOnce(&mut Option<ProjectPathMapping>) -> T,
) -> T {
    match claude_projects_root() {
        Ok(root) => with_project_path_mapping_at(&root, f),
        Err(_) => f(&mut None),
    }
}

pub(crate) fn with_project_path_mapping_at<T>(
    projects_root: &Path,
    f: impl FnOnce(&mut Option<ProjectPathMapping>) -> T,
) -> T {
    let mut caches = PROJECT_PATH_MAPPINGS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let Some(key) = crate::cli::projection::legacy_mapping_key(projects_root) else {
        drop(caches);
        return f(&mut None);
    };
    if !caches.contains_key(&key) && caches.len() >= MAX_MAPPING_PARTITIONS {
        caches.pop_first();
    }
    // Retain the legacy scan/invalidation lock ordering; no stale queued scan can
    // overwrite another root, and explicit invalidation clears all partitions.
    f(caches.entry(key).or_default())
}

/// 根据真实项目路径查找对应的 Claude 项目目录列表
/// 使用缓存避免重复扫描
fn get_project_dirs(project_path: &str) -> Vec<PathBuf> {
    with_project_path_mapping(|cache| {
        if cache.is_none() {
            *cache = Some(build_project_path_mapping());
        }
        cache
            .as_ref()
            .map(|m| lookup_project_dirs(m, project_path))
            .unwrap_or_default()
    })
}

/// 根据真实项目路径查目录列表:合并所有「精确相等或规范化等价」的 key 的目录并去重
/// (mapping key 是原始 cwd,可能同时存在 E:\Foo 与 e:/foo 两个 key;修复 Windows 下规范化 key 查空)。
pub(crate) fn lookup_project_dirs(
    mapping: &ProjectPathMapping,
    project_path: &str,
) -> Vec<PathBuf> {
    let n = normalize_path_str(project_path);
    let mut dirs: Vec<PathBuf> = mapping
        .iter()
        .filter(|(k, _)| k.as_str() == project_path || normalize_path_str(k) == n)
        .flat_map(|(_, v)| v.iter().cloned())
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

/// 清除项目路径映射缓存（供外部调用以强制刷新）
pub fn invalidate_project_path_mapping() {
    PROJECT_PATH_MAPPINGS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clear();
}

/// 从 JSONL 文件提取真实项目路径
pub(crate) fn extract_project_path_from_jsonl(project_dir: &Path) -> Option<String> {
    if !project_dir.exists() {
        return None;
    }

    // 从 JSONL/TXT 内容提取 cwd
    for entry in fs::read_dir(project_dir).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();

        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        // 只读取非 agent 开头的 jsonl 或 txt 文件
        if (ext == "jsonl" || ext == "txt")
            && !path
                .file_name()
                .map(|n| n.to_str().unwrap_or("").starts_with("agent-"))
                .unwrap_or(false)
        {
            let mut found = None;
            let _ = visit_jsonl_values(&path, |json| {
                if let Some(cwd) = json.get("cwd").and_then(|value| value.as_str()) {
                    found = Some(cwd.to_string());
                    return true;
                }
                false
            });
            if found.is_some() {
                return found;
            }
        }
    }

    None
}

/// 从 JSONL 提取真实项目路径(错误可传播版,供删除路径用)。
/// Ok(None)=目录不存在或无 cwd;Err=目录枚举/文件打开/读取失败。
/// 与吞错版不同,strict 版不把 IO 错误折叠成「无此项目」——否则 delete_sessions
/// 会把读取失败误判为项目消失而清标记、遗留文件。
pub(crate) fn extract_project_path_from_jsonl_strict(project_dir: &Path) -> Result<Option<String>> {
    match project_dir.try_exists() {
        Ok(true) => {}
        Ok(false) => return Ok(None),
        Err(e) => return Err(anyhow::anyhow!("check {}: {e}", project_dir.display())),
    }
    for entry in fs::read_dir(project_dir)? {
        let entry = entry?;
        let path = entry.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if (ext == "jsonl" || ext == "txt")
            && !path
                .file_name()
                .map(|n| n.to_str().unwrap_or("").starts_with("agent-"))
                .unwrap_or(false)
        {
            let mut found = None;
            visit_jsonl_values(&path, |json| {
                if let Some(cwd) = json.get("cwd").and_then(|v| v.as_str()) {
                    found = Some(cwd.to_string());
                    return true;
                }
                false
            })?; // 打开/读取错误传播
            if found.is_some() {
                return Ok(found);
            }
        }
    }
    Ok(None)
}

fn visit_jsonl_values<F>(path: &Path, mut visit: F) -> io::Result<()>
where
    F: FnMut(&serde_json::Value) -> bool,
{
    let file = File::open(path)?;
    let mut reader = io::BufReader::new(file);
    let mut line = Vec::new();

    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            continue;
        };
        if visit(&value) {
            break;
        }
    }

    Ok(())
}

pub(crate) fn scan_home_projects_at(projects_dir: &Path) -> Result<HomeProjectScan> {
    if !projects_dir.exists() {
        return Ok(HomeProjectScan {
            projects: Vec::new(),
            mapping: ProjectPathMapping::new(),
        });
    }

    let mut projects = Vec::new();
    let mut mapping = ProjectPathMapping::new();

    for entry in fs::read_dir(projects_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        let Some(real_path) = extract_project_path_from_jsonl(&path) else {
            continue;
        };
        mapping
            .entry(real_path.clone())
            .or_default()
            .push(path.clone());

        if !Path::new(&real_path).exists() {
            continue;
        }

        projects.push(Project {
            path: real_path.clone(),
            name: Path::new(&real_path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(&real_path)
                .to_string(),
            last_session_id: None,
            last_cost: None,
            last_duration: Some(get_project_last_modified(&path)),
        });
    }

    Ok(HomeProjectScan { projects, mapping })
}

/// 获取项目目录最后修改时间
pub(crate) fn get_project_last_modified(project_dir: &Path) -> u64 {
    if !project_dir.exists() {
        return 0;
    }

    let mut max_time = 0u64;

    if let Ok(entries) = fs::read_dir(project_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if (ext == "jsonl" || ext == "txt")
                && !path
                    .file_name()
                    .map(|n| n.to_str().unwrap_or("").starts_with("agent-"))
                    .unwrap_or(false)
            {
                if let Ok(meta) = fs::metadata(&path) {
                    if let Ok(modified) = meta.modified() {
                        let millis = modified
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);
                        max_time = max_time.max(millis);
                    }
                }
            }
        }
    }

    if max_time == 0 {
        if let Ok(meta) = fs::metadata(project_dir) {
            if let Ok(modified) = meta.modified() {
                max_time = modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
            }
        }
    }

    max_time
}

// ==================== 公开函数 ====================

/// 首页数据（一次遍历同时返回项目和近期会话）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeData {
    pub projects: Vec<Project>,
    pub recent_sessions: Vec<SessionInfo>,
    pub has_more: bool,
    /// 启动摘要（基于全量 projects 计算，含分页外项目）：合并自原 get_project_startup_state，
    /// 消除启动时 get_projects(None,None) 的重复全扫。
    pub startup_state: ProjectStartupState,
}

/// 一次遍历获取首页所需全部数据，避免重复 IO
#[allow(dead_code)] // Phase 0 与 direct/reference 基准路径保留。
pub fn get_home_data(
    project_limit: usize,
    session_limit: usize,
    last_opened: &str,
    hidden: &[String],
) -> Result<HomeData> {
    let claude_dir = get_claude_dir()?;
    let projects_dir = claude_dir.join("projects");

    if !projects_dir.exists() {
        // 空目录：仍经 assemble 算 startup_state（无项目 -> has_any=false）
        return Ok(assemble_home_data(
            Vec::new(),
            Vec::new(),
            last_opened,
            hidden,
            project_limit,
            session_limit,
        ));
    }

    let scan = with_project_path_mapping_at(&projects_dir, |cache| -> Result<HomeProjectScan> {
        let scan = scan_home_projects_at(&projects_dir)?;
        *cache = Some(scan.mapping.clone());
        Ok(scan)
    })?;

    let mut all_sessions = Vec::new();
    let mut sessions_by_path: HashMap<String, Vec<SessionInfo>> = HashMap::new();

    for project in &scan.projects {
        // 同一次遍历中收集每个项目的前 3 条会话
        let sessions = sessions_by_path
            .entry(project.path.clone())
            .or_insert_with(|| {
                scan.mapping
                    .get(&project.path)
                    .map(|dirs| get_sessions_from_dirs(&project.path, dirs, 3, 0))
                    .transpose()
                    .unwrap_or_default()
                    .unwrap_or_default()
            })
            .clone();
        all_sessions.extend(sessions);
    }

    // 排序 + 分页 + startup_state 统一在 assemble_home_data（纯函数，已测）
    Ok(assemble_home_data(
        scan.projects,
        all_sessions,
        last_opened,
        hidden,
        project_limit,
        session_limit,
    ))
}

/// 收尾：快照 stats + finish 组装 IndexedResult（各 indexed 函数共用，消除重复收尾结构）。
fn finish_resolver<T>(resolver: SessionNameResolver, value: T) -> IndexedResult<T> {
    let stats = resolver.stats();
    let pending_flush = resolver.finish();
    IndexedResult {
        value,
        pending_flush,
        stats,
    }
}

pub fn get_home_data_indexed(
    project_limit: usize,
    session_limit: usize,
    last_opened: &str,
    hidden: &[String],
) -> Result<IndexedResult<HomeData>> {
    let projects_dir = get_claude_dir()?.join("projects");
    let index_store = SessionNameIndexStore::production()?;
    get_home_data_indexed_at(
        &projects_dir,
        project_limit,
        session_limit,
        last_opened,
        hidden,
        &index_store,
        current_time_ms(),
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn get_home_data_indexed_at(
    projects_dir: &Path,
    project_limit: usize,
    session_limit: usize,
    last_opened: &str,
    hidden: &[String],
    index_store: &SessionNameIndexStore,
    cached_at_ms: u64,
    before_resolve: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
) -> Result<IndexedResult<HomeData>> {
    let snapshot = index_store.read_snapshot();
    let mut resolver = SessionNameResolver::new(snapshot, cached_at_ms);
    if !projects_dir.exists() {
        return Ok(finish_resolver(
            resolver,
            assemble_home_data(
                Vec::new(),
                Vec::new(),
                last_opened,
                hidden,
                project_limit,
                session_limit,
            ),
        ));
    }

    let scan = with_project_path_mapping_at(projects_dir, |cache| -> Result<HomeProjectScan> {
        let scan = scan_home_projects_at(projects_dir)?;
        *cache = Some(scan.mapping.clone());
        Ok(scan)
    })?;
    let mut all_sessions = Vec::new();
    let mut completed_paths = HashSet::new();
    for project in &scan.projects {
        if !completed_paths.insert(project.path.clone()) {
            continue;
        }
        if let Some(project_dirs) = scan.mapping.get(&project.path) {
            // 单项目会话读取失败不拖垮整个首页（spec §7：跳过该项目、仍返回其他首页数据）。
            // 只有顶层系统性 IO 错误（projects_dir 缺失 / scan 失败）才向上返回 Err。
            // before_resolve 在枚举前触发（供测试注入目录级故障，验证失败隔离分支）。
            if let Some(before_resolve) = before_resolve.as_deref() {
                before_resolve();
            }
            match resolve_session_entries(&project.path, project_dirs, 3, 0, &mut resolver, None) {
                Ok(sessions) => all_sessions.extend(sessions),
                Err(error) => log::warn!(
                    "home: skipping project {:?} sessions: {}",
                    project.path,
                    error
                ),
            }
        }
    }
    let value = assemble_home_data(
        scan.projects,
        all_sessions,
        last_opened,
        hidden,
        project_limit,
        session_limit,
    );
    Ok(finish_resolver(resolver, value))
}

/// 组装首页数据（纯函数）：排序 + 分页 + 计算 startup_state（基于全量 projects）。
/// 不读文件系统，便于单元测试。get_home_data 扫描后调用。
/// startup_state 用全量 projects（含分页外），与原 get_project_startup_state 语义一致。
pub(crate) fn assemble_home_data(
    mut projects: Vec<Project>,
    mut all_sessions: Vec<SessionInfo>,
    last_opened: &str,
    hidden: &[String],
    project_limit: usize,
    session_limit: usize,
) -> HomeData {
    // 按最后修改时间降序
    projects.sort_by(|a, b| {
        b.last_duration
            .unwrap_or(0)
            .cmp(&a.last_duration.unwrap_or(0))
    });
    // startup_state 基于全量 projects（含分页外），与原 get_project_startup_state 语义一致
    let startup_state = compute_project_startup_state(&projects, last_opened, hidden);
    let has_more = projects.len() > project_limit;
    let paginated_projects: Vec<Project> = projects.into_iter().take(project_limit).collect();
    all_sessions.sort_by_key(|b| std::cmp::Reverse(b.last_active_at));
    all_sessions.truncate(session_limit);
    HomeData {
        projects: paginated_projects,
        recent_sessions: all_sessions,
        has_more,
        startup_state,
    }
}

/// 获取项目列表（支持分页）
pub fn get_projects(limit: Option<usize>, offset: Option<usize>) -> Result<Vec<Project>> {
    let claude_dir = get_claude_dir()?;
    let projects_dir = claude_dir.join("projects");

    if !projects_dir.exists() {
        return Ok(Vec::new());
    }

    let mut projects = Vec::new();

    for entry in fs::read_dir(&projects_dir)? {
        let entry = entry?;
        let path = entry.path();

        if !path.is_dir() {
            continue;
        }

        let real_path = match extract_project_path_from_jsonl(&path) {
            Some(p) => p,
            None => {
                log::warn!("Could not extract path from JSONL for {:?}", path);
                continue;
            }
        };

        // 跳过原始路径已不存在的项目
        if !Path::new(&real_path).exists() {
            continue;
        }

        let last_modified = get_project_last_modified(&path);

        let project = Project {
            path: real_path.clone(),
            name: Path::new(&real_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&real_path)
                .to_string(),
            last_session_id: None,
            last_cost: None,
            last_duration: Some(last_modified),
        };

        projects.push(project);
    }

    // 按最后修改时间排序
    projects.sort_by(|a, b| {
        b.last_duration
            .unwrap_or(0)
            .cmp(&a.last_duration.unwrap_or(0))
    });

    // 分页
    let offset = offset.unwrap_or(0);
    let limit = limit.unwrap_or(projects.len());
    let start = offset.min(projects.len());
    let end = (offset + limit).min(projects.len());

    Ok(projects[start..end].to_vec())
}

/// 获取项目信息
pub fn get_project_info(path: &str) -> Result<Option<Project>> {
    let projects = get_projects(None, None)?;
    Ok(projects.iter().find(|p| p.path == path).cloned())
}

/// 启动摘要：单个项目信息（注入前端缓存用）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub path: String,
    pub name: String,
    pub exists: bool,
}

/// 启动摘要：项目存在性 + 可见性 + lastOpened 信息
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectStartupState {
    pub has_any_project: bool,
    pub has_visible_project: bool,
    pub last_opened_project_info: Option<ProjectInfo>,
}

/// 路径规范化（与前端 normalizePath 一致）：统一正斜杠 + 去尾斜杠，
/// 平台感知大小写：Linux 区分大小写（不 lower），Windows/macOS 不区分（lower）。
/// POSIX 根 '/' 去尾斜杠后恢复 '/'，避免空串 key。
pub(crate) fn normalize_path_str(p: &str) -> String {
    normalize_path_inner(p, cfg!(target_os = "linux"))
}

/// 校验会话 ID 可作为单个文件名组件(防路径逃逸)。拒绝空、路径分隔符、冒号、分号、
/// NUL、`.`/`..`、Windows 保留设备名。合法返回 Ok(())，否则 Err(reason)。
pub(crate) fn validate_session_id_component(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("session id is empty".to_string());
    }
    if id.contains('/')
        || id.contains('\\')
        || id.contains(':')
        || id.contains(';')
        || id.contains('\0')
    {
        return Err(format!(
            "session id has path separators or special chars: {id}"
        ));
    }
    if id == "." || id == ".." {
        return Err(format!("session id is dot path: {id}"));
    }
    // Windows 保留设备名(大小写不敏感);取扩展名前的主干比较
    let stem = id.split('.').next().unwrap_or(id);
    let upper = stem.to_ascii_uppercase();
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if reserved.contains(&upper.as_str()) {
        return Err(format!("session id is a windows reserved name: {id}"));
    }
    // agent- 前缀是子代理文件,不是用户会话(与 enumerate_session_entries 排除规则一致)
    if id.starts_with("agent-") {
        return Err(format!("session id is agent-prefixed: {id}"));
    }
    Ok(())
}

/// 平台感知规范化核心（注入 case_sensitive，便于单元测试在任意宿主验证两支）：
/// - case_sensitive=true（Linux）：保留大小写身份
/// - case_sensitive=false（Windows/macOS）：lower 后合并等价身份
pub(crate) fn normalize_path_inner(p: &str, case_sensitive: bool) -> String {
    let s = p.replace('\\', "/");
    let trimmed = s.trim_end_matches('/');
    let mut result = if case_sensitive {
        trimmed.to_string()
    } else {
        trimmed.to_lowercase()
    };
    // POSIX 根 '/' 被去成空串 -> 恢复 '/'（与前端 normalizePath 一致，避免空串 key）
    if result.is_empty() && !p.is_empty() {
        result = "/".to_string();
    }
    result
}

/// 启动决策纯函数：基于已提取真实 cwd 的 Vec<Project> 计算 has_any/has_visible/last_info。
/// 不读文件系统，便于单元测试（测试构造 Vec<Project>）。
pub(crate) fn compute_project_startup_state(
    projects: &[Project],
    last_opened: &str,
    hidden: &[String],
) -> ProjectStartupState {
    let hidden_set: std::collections::HashSet<String> =
        hidden.iter().map(|p| normalize_path_str(p)).collect();

    let has_any = !projects.is_empty();
    let has_visible = projects
        .iter()
        .any(|p| !hidden_set.contains(&normalize_path_str(&p.path)));

    // lastOpened 为空 -> None（首次启动）；否则填充 info，exists 由规范化比较决定
    let last_opened_project_info = if last_opened.is_empty() {
        None
    } else {
        let norm = normalize_path_str(last_opened);
        let exists = projects.iter().any(|p| normalize_path_str(&p.path) == norm);
        // name 取 lastOpened 末段（与 get_projects 的 name 推导一致：取 path 末段目录名）
        let name = last_opened
            .replace('\\', "/")
            .split('/')
            .rfind(|s| !s.is_empty())
            .unwrap_or(last_opened)
            .to_string();
        Some(ProjectInfo {
            path: last_opened.to_string(),
            name,
            exists,
        })
    };

    ProjectStartupState {
        has_any_project: has_any,
        has_visible_project: has_visible,
        last_opened_project_info,
    }
}

/// 从 JSONL 提取会话名称
pub(crate) fn extract_session_name(jsonl_path: &Path) -> String {
    crate::session_name_index::parse_session_name_full(jsonl_path)
        .map(|parsed| parsed.name)
        .unwrap_or_else(|_| "Unnamed session".to_string())
}

/// 轻量会话条目（仅文件元数据，不读内容）
pub(crate) struct SessionEntry {
    pub(crate) session_id: String,
    pub(crate) project_dir: PathBuf,
    pub(crate) file_name: String,
    pub(crate) path: PathBuf,
    pub(crate) stamp: FileStamp,
    pub(crate) last_active_at: u64,
}

#[derive(Debug)]
pub(crate) struct SessionDirectoryEnumeration {
    pub(crate) project_dir: PathBuf,
    pub(crate) live_file_names: BTreeSet<String>,
    pub(crate) complete: bool,
}

pub(crate) fn session_entry_from_path(project_dir: &Path, path: PathBuf) -> SessionEntry {
    let metadata = fs::metadata(&path).ok();
    let stamp = metadata
        .as_ref()
        .and_then(|metadata| FileStamp::from_metadata(metadata).ok())
        .unwrap_or(FileStamp {
            observed_length: 0,
            modified_secs: 0,
            modified_nanos: 0,
        });
    let last_active_at = metadata
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    SessionEntry {
        session_id: path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string(),
        project_dir: project_dir.to_path_buf(),
        file_name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path,
        stamp,
        last_active_at,
    }
}

pub(crate) fn get_sessions_from_dirs(
    project_path: &str,
    project_dirs: &[PathBuf],
    limit: usize,
    offset: usize,
) -> Result<Vec<SessionInfo>> {
    let (mut entries, _) = enumerate_session_entries(project_dirs)?;
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.last_active_at));
    let start = offset.min(entries.len());
    let end = offset.saturating_add(limit).min(entries.len());
    Ok(entries[start..end]
        .iter()
        .map(|entry| SessionInfo {
            session_id: entry.session_id.clone(),
            name: extract_session_name(&entry.path),
            project_path: project_path.to_string(),
            last_active_at: entry.last_active_at,
        })
        .collect())
}

fn enumerate_session_entries(
    project_dirs: &[PathBuf],
) -> Result<(Vec<SessionEntry>, Vec<SessionDirectoryEnumeration>)> {
    if project_dirs.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    let mut entries = Vec::new();
    let mut directories = Vec::new();

    for project_dir in project_dirs {
        if !project_dir.exists() {
            continue;
        }
        let read_dir = match fs::read_dir(project_dir) {
            Ok(read_dir) => read_dir,
            Err(error) => {
                directories.push(SessionDirectoryEnumeration {
                    project_dir: project_dir.clone(),
                    live_file_names: BTreeSet::new(),
                    complete: false,
                });
                return Err(error.into());
            }
        };
        let mut live_file_names = BTreeSet::new();
        for entry in read_dir {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    directories.push(SessionDirectoryEnumeration {
                        project_dir: project_dir.clone(),
                        live_file_names,
                        complete: false,
                    });
                    return Err(error.into());
                }
            };
            let path = entry.path();

            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if (ext == "jsonl" || ext == "txt")
                && !path
                    .file_name()
                    .map(|n| n.to_str().unwrap_or("").starts_with("agent-"))
                    .unwrap_or(false)
            {
                let session_entry = session_entry_from_path(project_dir, path);
                live_file_names.insert(session_entry.file_name.clone());
                entries.push(session_entry);
            }
        }
        directories.push(SessionDirectoryEnumeration {
            project_dir: project_dir.clone(),
            live_file_names,
            complete: true,
        });
    }
    Ok((entries, directories))
}

fn resolve_session_entries(
    project_path: &str,
    project_dirs: &[PathBuf],
    limit: usize,
    offset: usize,
    resolver: &mut SessionNameResolver,
    before_resolve: Option<&(dyn Fn() + Send + Sync)>,
) -> Result<Vec<SessionInfo>> {
    let (mut entries, directories) = enumerate_session_entries(project_dirs)?;
    entries.sort_by_key(|b| std::cmp::Reverse(b.last_active_at));
    let start = offset.min(entries.len());
    let end = offset.saturating_add(limit).min(entries.len());
    if let Some(before_resolve) = before_resolve {
        before_resolve();
    }
    let sessions = entries[start..end]
        .iter()
        .map(|entry| {
            let resolution = resolver.resolve(&entry.project_dir, &entry.path, entry.stamp);
            SessionInfo {
                session_id: entry.session_id.clone(),
                name: resolution.name,
                project_path: project_path.to_string(),
                last_active_at: entry.last_active_at,
            }
        })
        .collect::<Vec<_>>();
    for directory in directories {
        resolver.record_directory(
            &directory.project_dir,
            directory.live_file_names,
            directory.complete,
        );
    }
    Ok(sessions)
}

pub(crate) fn get_sessions_indexed_at(
    project_path: &str,
    project_dirs: &[PathBuf],
    limit: usize,
    offset: usize,
    index_store: &SessionNameIndexStore,
    cached_at_ms: u64,
    before_resolve: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
) -> Result<IndexedResult<Vec<SessionInfo>>> {
    let snapshot = index_store.read_snapshot();
    let mut resolver = SessionNameResolver::new(snapshot, cached_at_ms);
    let value = resolve_session_entries(
        project_path,
        project_dirs,
        limit,
        offset,
        &mut resolver,
        before_resolve.as_deref(),
    )?;
    resolver.ensure_maintenance_complete()?;
    Ok(finish_resolver(resolver, value))
}

/// 获取会话列表
#[allow(dead_code)] // Phase 0 与 direct/reference 回归路径保留。
pub fn get_sessions(project_path: &str, limit: usize, offset: usize) -> Result<Vec<SessionInfo>> {
    let project_dirs = get_project_dirs(project_path);
    get_sessions_from_dirs(project_path, &project_dirs, limit, offset)
}

pub fn get_sessions_indexed(
    project_path: &str,
    limit: usize,
    offset: usize,
) -> Result<IndexedResult<Vec<SessionInfo>>> {
    let project_dirs = get_project_dirs(project_path);
    let index_store = SessionNameIndexStore::production()?;
    get_sessions_indexed_at(
        project_path,
        &project_dirs,
        limit,
        offset,
        &index_store,
        current_time_ms(),
        None,
    )
}

/// 获取所有项目的近期会话（跨项目，按 lastActiveAt 降序排列）
#[allow(dead_code)] // Phase 0 与 direct/reference 回归路径保留。
pub fn get_all_recent_sessions(limit: usize) -> Result<Vec<SessionInfo>> {
    let projects = get_projects(None, None)?;
    let mut all_sessions = Vec::new();

    // 每个项目只取前 3 条，减少 IO 开销
    let per_project = 3.min(limit);

    for project in &projects {
        if let Ok(sessions) = get_sessions(&project.path, per_project, 0) {
            all_sessions.extend(sessions);
        }
    }

    // 按 lastActiveAt 降序排列
    all_sessions.sort_by_key(|b| std::cmp::Reverse(b.last_active_at));

    // 截断到 limit 条
    all_sessions.truncate(limit);

    Ok(all_sessions)
}

pub fn get_all_recent_sessions_indexed(limit: usize) -> Result<IndexedResult<Vec<SessionInfo>>> {
    let projects_dir = get_claude_dir()?.join("projects");
    let index_store = SessionNameIndexStore::production()?;
    get_all_recent_sessions_indexed_at(&projects_dir, limit, &index_store, current_time_ms(), None)
}

pub(crate) fn get_all_recent_sessions_indexed_at(
    projects_dir: &Path,
    limit: usize,
    index_store: &SessionNameIndexStore,
    cached_at_ms: u64,
    before_resolve: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
) -> Result<IndexedResult<Vec<SessionInfo>>> {
    let snapshot = index_store.read_snapshot();
    let mut resolver = SessionNameResolver::new(snapshot, cached_at_ms);
    if !projects_dir.exists() {
        return Ok(finish_resolver(resolver, Vec::new()));
    }
    let scan = scan_home_projects_at(projects_dir)?;
    let mut all_sessions = Vec::new();
    let mut completed_paths = HashSet::new();
    let per_project = 3.min(limit);
    for project in &scan.projects {
        if !completed_paths.insert(project.path.clone()) {
            continue;
        }
        if let Some(project_dirs) = scan.mapping.get(&project.path) {
            // 单项目会话读取失败不拖垮整个 all-recent（spec §7：跳过该项目、仍返回其他）。
            // before_resolve 在枚举前触发（供测试注入目录级故障，验证失败隔离分支）。
            if let Some(before_resolve) = before_resolve.as_deref() {
                before_resolve();
            }
            match resolve_session_entries(
                &project.path,
                project_dirs,
                per_project,
                0,
                &mut resolver,
                None,
            ) {
                Ok(sessions) => all_sessions.extend(sessions),
                Err(error) => log::warn!(
                    "all-recent: skipping project {:?} sessions: {}",
                    project.path,
                    error
                ),
            }
        }
    }
    all_sessions.sort_by_key(|session| std::cmp::Reverse(session.last_active_at));
    all_sessions.truncate(limit);
    Ok(finish_resolver(resolver, all_sessions))
}

fn current_time_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// 获取会话总数
pub fn get_session_count(project_path: &str) -> Result<usize> {
    let project_dirs = get_project_dirs(project_path);

    if project_dirs.is_empty() {
        return Ok(0);
    }

    let mut count = 0;
    for project_dir in &project_dirs {
        if !project_dir.exists() {
            continue;
        }

        count += fs::read_dir(project_dir)?
            .filter(|e| {
                e.as_ref()
                    .ok()
                    .map(|entry| {
                        let path = entry.path();
                        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                        (ext == "jsonl" || ext == "txt")
                            && !path
                                .file_name()
                                .map(|n| n.to_str().unwrap_or("").starts_with("agent-"))
                                .unwrap_or(false)
                    })
                    .unwrap_or(false)
            })
            .count();
    }

    Ok(count)
}

/// 获取会话详情
pub fn get_session_details(project_path: &str, session_id: &str) -> Result<Option<SessionDetails>> {
    let project_dirs = get_project_dirs(project_path);
    get_session_details_at(&project_dirs, session_id)
}

/// 会话详情核心（目录列表显式传入，便于测试）。
pub(crate) fn get_session_details_at(
    project_dirs: &[PathBuf],
    session_id: &str,
) -> Result<Option<SessionDetails>> {
    // session_id 来自前端且直接参与 dir.join；`..` 组件或绝对路径会逃出项目目录读任意文件
    validate_session_id_component(session_id).map_err(anyhow::Error::msg)?;
    let session_file = project_dirs
        .iter()
        .flat_map(|dir| {
            let jsonl = dir.join(format!("{}.jsonl", session_id));
            let txt = dir.join(format!("{}.txt", session_id));
            vec![jsonl, txt]
        })
        .find(|f| f.exists());

    let session_file = match session_file {
        Some(f) => f,
        None => return Ok(None),
    };

    let content = fs::read_to_string(&session_file)?;
    let mut message_count = 0;
    let mut total_tokens = 0u64;
    let mut total_cost = 0.0;
    let mut created_at: Option<u64> = None;
    let mut title = crate::session_name_index::SessionNameState::default();

    for line in content.lines() {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
            // 创建时间
            if created_at.is_none() {
                if let Some(ts) = json.get("timestamp").and_then(|v| v.as_str()) {
                    created_at = Some(parse_timestamp(ts));
                }
            }

            // 消息计数
            let msg_type = json.get("type").and_then(|v| v.as_str());
            if msg_type == Some("user") || msg_type == Some("assistant") {
                message_count += 1;
            }

            // Token 统计
            if let Some(usage) = json.get("usage") {
                if let Some(input) = usage.get("input_tokens").and_then(|v| v.as_u64()) {
                    total_tokens += input;
                }
                if let Some(output) = usage.get("output_tokens").and_then(|v| v.as_u64()) {
                    total_tokens += output;
                }
            }

            // 成本
            if let Some(cost) = json.get("costUSD").and_then(|v| v.as_f64()) {
                total_cost += cost;
            }

            title.observe(&json, session_id);
        }
    }

    let name = title.into_name();

    let last_active_at = fs::metadata(&session_file)
        .and_then(|m| m.modified())
        .map(|t| {
            t.duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        })
        .unwrap_or(0);

    Ok(Some(SessionDetails {
        session_id: session_id.to_string(),
        name,
        message_count,
        total_tokens: if total_tokens > 0 {
            Some(total_tokens)
        } else {
            None
        },
        total_cost: if total_cost > 0.0 {
            Some(total_cost)
        } else {
            None
        },
        created_at,
        last_active_at,
    }))
}

/// 会话搜索结果（含消息片段）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSearchResult {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub name: String,
    #[serde(rename = "projectPath")]
    pub project_path: String,
    #[serde(rename = "lastActiveAt")]
    pub last_active_at: u64,
    pub snippet: String,
}

/// 搜索会话消息内容
pub fn search_session_messages(
    project_path: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<SessionSearchResult>> {
    let project_dirs = get_project_dirs(project_path);
    if project_dirs.is_empty() {
        return Ok(Vec::new());
    }

    Ok(search_session_messages_in_dirs(
        &project_dirs,
        project_path,
        query,
        limit,
    ))
}

/// 在指定项目目录下搜索会话消息（核心逻辑，可测试）
/// 从每个文件最新行往回扫描全部行，命中第一个匹配即停止，snippet 取最新匹配
pub(crate) fn search_session_messages_in_dirs(
    project_dirs: &[PathBuf],
    project_path: &str,
    query: &str,
    limit: usize,
) -> Vec<SessionSearchResult> {
    let query_lower = query.to_lowercase();
    let mut results = Vec::new();

    for project_dir in project_dirs {
        if !project_dir.exists() {
            continue;
        }

        let entries = match fs::read_dir(project_dir) {
            Ok(e) => e,
            Err(_) => continue,
        };

        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.path();

            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let is_agent = path
                .file_name()
                .map(|n| n.to_str().unwrap_or("").starts_with("agent-"))
                .unwrap_or(false);
            if (ext != "jsonl" && ext != "txt") || is_agent {
                continue;
            }

            let session_id = path
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();

            let content = match fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => continue,
            };

            let name = extract_session_name(&path);
            let lines: Vec<&str> = content.lines().collect();
            let mut matched_snippet: Option<String> = None;

            // 从末尾开始扫描全部行（最新消息优先）
            for line in lines.iter().rev() {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    let msg_type = json.get("type").and_then(|v| v.as_str());

                    if msg_type == Some("user") || msg_type == Some("assistant") {
                        if let Some(msg_content) = json
                            .get("message")
                            .and_then(|m| m.get("content"))
                            .and_then(|c| c.as_str())
                        {
                            if msg_content.to_lowercase().contains(&query_lower) {
                                let chars: Vec<char> = msg_content.chars().collect();
                                let lower_content: String =
                                    chars.iter().collect::<String>().to_lowercase();
                                let match_pos = lower_content.find(&query_lower).unwrap_or(0);
                                let char_match_pos = lower_content[..match_pos].chars().count();
                                let start = char_match_pos.saturating_sub(30);
                                let end =
                                    (char_match_pos + query.chars().count() + 70).min(chars.len());
                                let snippet_raw: String = chars[start..end].iter().collect();
                                matched_snippet = Some(if start > 0 || end < chars.len() {
                                    format!("...{}...", snippet_raw)
                                } else {
                                    snippet_raw
                                });
                                break;
                            }
                        }
                    }
                }
            }

            if let Some(snippet) = matched_snippet {
                let last_active_at = fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .map(|t| {
                        t.duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0)
                    })
                    .unwrap_or(0);

                results.push(SessionSearchResult {
                    session_id,
                    name,
                    project_path: project_path.to_string(),
                    last_active_at,
                    snippet,
                });
            }
        }
    }

    results.sort_by_key(|b| std::cmp::Reverse(b.last_active_at));
    results.truncate(limit);
    results
}

/// 解析 ISO 时间戳
pub(crate) fn parse_timestamp(ts: &str) -> u64 {
    // 简单解析 ISO 格式时间戳
    // 2024-01-01T00:00:00Z -> milliseconds
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(ts) {
        dt.timestamp_millis() as u64
    } else {
        0
    }
}

/// 获取应用配置
pub fn get_app_config() -> Result<AppConfig> {
    let config_path = get_gui_config_path()?;

    if !config_path.exists() {
        return Ok(AppConfig {
            default_continue: Some(true),
            default_skip_permissions: Some(false),
            default_custom_args: Some("".to_string()),
            theme: Some("light".to_string()),
            font_size: Some(12),
            hidden_projects: Some(Vec::new()),
            ..Default::default()
        });
    }

    let content = fs::read_to_string(&config_path)?;
    let config: AppConfig =
        serde_json::from_str(&content).context("Failed to parse config.json")?;

    Ok(config)
}

/// 更新应用配置
pub fn update_app_config(updates: serde_json::Value) -> Result<()> {
    update_app_config_at(&get_gui_config_path()?, updates)
}

/// Preserve stored compatibility/future keys that are not part of the read DTO.
/// The write contract remains an explicit top-level delta, never a DTO replacement.
pub(crate) fn update_app_config_at(config_path: &Path, updates: serde_json::Value) -> Result<()> {
    update_app_config_admitted(
        config_path,
        updates,
        &crate::version_history::maintenance::process_admissions(),
        // 临时文件完整落盘后原子替换，消除「截断旧文件再写新内容」的崩溃窗口
        write_bytes_atomic,
    )
}

pub(crate) fn update_app_config_admitted(
    config_path: &Path,
    updates: serde_json::Value,
    gate: &crate::version_history::maintenance::AdmissionGate,
    write: impl FnOnce(&Path, &[u8]) -> std::io::Result<()>,
) -> Result<()> {
    let mut admission = gate
        .begin_mutation()
        .map_err(|e| anyhow::anyhow!(e.code))?
        .preparing();
    let config_dir = config_path
        .parent()
        .context("Could not get parent directory of config path")?;
    if !config_dir.exists() {
        fs::create_dir_all(config_dir)?;
    }
    // 与 projects.json 同款：绑定永不 rename 的独立 lock 文件，跨进程排他后再读改写，
    // 避免两实例「读旧→merge→写」交错丢字段
    let lock_path = config_path.with_extension("json.lock");
    ensure_parent(&lock_path)?;
    let lock_file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)?;
    acquire_lock_with_label(
        &lock_file,
        /*exclusive*/ true,
        Duration::from_secs(5),
        "config.json",
    )?;
    let result: Result<()> = (|| {
        let existing_json = if config_path.exists() {
            let content = fs::read_to_string(config_path)?;
            let existing: serde_json::Value =
                serde_json::from_str(&content).context("Failed to parse config.json")?;
            if !existing.is_object() {
                bail!("App config must be an object");
            }
            existing
        } else {
            serde_json::json!({
                "defaultContinue": true, "defaultSkipPermissions": false,
                "defaultCustomArgs": "", "theme": "light", "fontSize": 12,
                "hiddenProjects": []
            })
        };
        let merged = merge_json_values(existing_json, updates);
        let content = serde_json::to_string_pretty(&merged)?;
        let ticket = admission.begin_write();
        write(config_path, content.as_bytes())?;
        ticket.completed_authoritative_write();
        Ok(())
    })();
    let _ = lock_file.unlock();
    result
}

/// 合并 JSON 值
pub(crate) fn merge_json_values(
    base: serde_json::Value,
    updates: serde_json::Value,
) -> serde_json::Value {
    match (base, updates) {
        (serde_json::Value::Object(mut base_map), serde_json::Value::Object(updates_map)) => {
            for (key, value) in updates_map {
                if value.is_null() {
                    base_map.remove(&key);
                } else {
                    base_map.insert(key, value);
                }
            }
            serde_json::Value::Object(base_map)
        }
        (_, updates) => updates,
    }
}

/// 项目置顶 + 会话存档 + 项目别名持久化状态（~/.cc-box/projects.json）
/// 与 config.json 分开存储，仅承载前端派生的视图状态。
/// displayNames 容错：缺失/null/非 object 返空 map；object 内非 string 值跳过该条目，
/// 避免旧/损坏文件的单个坏值导致整体解析失败 -> 启动加载门禁误判。
pub(crate) const MAX_SESSION_UI_RECORDS: usize = 10_000;
pub(crate) const MAX_LAUNCH_PREFERENCES: usize = 10_000;
const MAX_SESSION_TITLE_CHARS: usize = 200;
const MAX_ID_CHARS: usize = 256;
const MAX_PROJECT_PATH_CHARS: usize = 32_768;

pub use crate::session_ui_record::SessionUiRecord;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLaunchPreference {
    pub last_cli: String,
    pub claude_launch_config_id: Option<String>,
    pub codex_launch_config_id: Option<String>,
    pub opencode_launch_config_id: Option<String>,
    pub antigravity_launch_config_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectsState {
    #[serde(rename = "pinnedProjects", default)]
    pub pinned_projects: Vec<String>,
    #[serde(rename = "archivedSessions", default)]
    pub archived_sessions: HashMap<String, Vec<String>>,
    #[serde(
        rename = "displayNames",
        default,
        deserialize_with = "deserialize_display_names"
    )]
    pub display_names: HashMap<String, String>,
    #[serde(
        rename = "sessionRecords",
        default,
        deserialize_with = "deserialize_session_records"
    )]
    pub session_records: HashMap<String, SessionUiRecord>,
    #[serde(
        rename = "launchPreferences",
        default,
        deserialize_with = "deserialize_launch_preferences"
    )]
    pub launch_preferences: HashMap<String, ProjectLaunchPreference>,
}

/// displayNames 容错反序列化：
/// - None / Null / 非 object -> 空 map
/// - object 内值非 string（数字/数组/对象/null）-> 跳过该条目（不整体失败）
pub(crate) fn deserialize_display_names<'de, D>(
    deserializer: D,
) -> Result<HashMap<String, String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt: Option<serde_json::Value> = Option::deserialize(deserializer)?;
    match opt {
        None | Some(serde_json::Value::Null) => Ok(HashMap::new()),
        Some(serde_json::Value::Object(map)) => {
            let mut out = HashMap::with_capacity(map.len());
            for (k, v) in map {
                if let serde_json::Value::String(s) = v {
                    out.insert(k, s);
                }
                // 非 string 值：跳过该条目
            }
            Ok(out)
        }
        // displayNames 是数组/数字/字符串等非 object -> 容错返空
        Some(_) => Ok(HashMap::new()),
    }
}

fn valid_bounded_text(value: &str, maximum: usize, allow_empty: bool) -> bool {
    (allow_empty || !value.is_empty()) && !value.contains('\0') && value.chars().count() <= maximum
}

pub(crate) fn validate_session_record_key(value: &str) -> Result<()> {
    if !valid_bounded_text(value, 8_192, false) {
        bail!("invalid session record key");
    }
    Ok(())
}

pub(crate) fn validate_project_path_identity(value: &str) -> Result<()> {
    if !valid_bounded_text(value, MAX_PROJECT_PATH_CHARS, false) {
        bail!("invalid project path");
    }
    Ok(())
}

pub(crate) fn validate_session_ui_record(value: &SessionUiRecord) -> Result<()> {
    if value
        .last_opened_at
        .is_some_and(|at| at > 9_007_199_254_740_991)
    {
        bail!("invalid session opening time");
    }
    if !matches!(value.runtime.as_str(), "legacy-claude" | "native-cli") {
        bail!("invalid session runtime");
    }
    if !matches!(
        value.cli.as_str(),
        "claude" | "codex" | "opencode" | "antigravity"
    ) {
        bail!("invalid session cli");
    }
    validate_project_path_identity(&value.project_path)?;
    if !valid_bounded_text(&value.adapter_session_id, MAX_ID_CHARS, false) {
        bail!("invalid adapter session id");
    }
    if let Some(native_session_id) = value.native_session_id.as_deref() {
        if !valid_bounded_text(native_session_id, MAX_ID_CHARS, false) {
            bail!("invalid native session id");
        }
    }
    if !valid_bounded_text(&value.title, MAX_SESSION_TITLE_CHARS, true) {
        bail!("invalid session title");
    }
    Ok(())
}

pub(crate) fn validate_project_launch_preference(value: &ProjectLaunchPreference) -> Result<()> {
    if !matches!(
        value.last_cli.as_str(),
        "claude" | "codex" | "opencode" | "antigravity"
    ) {
        bail!("invalid launch preference cli");
    }
    for id in [
        value.claude_launch_config_id.as_deref(),
        value.codex_launch_config_id.as_deref(),
        value.opencode_launch_config_id.as_deref(),
        value.antigravity_launch_config_id.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if !valid_bounded_text(id, MAX_ID_CHARS, false) {
            bail!("invalid launch configuration id");
        }
    }
    Ok(())
}

pub(crate) fn deserialize_session_records<'de, D>(
    deserializer: D,
) -> Result<HashMap<String, SessionUiRecord>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt: Option<serde_json::Value> = Option::deserialize(deserializer)?;
    let Some(serde_json::Value::Object(map)) = opt else {
        return Ok(HashMap::new());
    };
    let mut entries: Vec<_> = map.into_iter().collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = HashMap::new();
    for (key, raw) in entries {
        if out.len() >= MAX_SESSION_UI_RECORDS {
            break;
        }
        if validate_session_record_key(&key).is_err() {
            continue;
        }
        let Ok(record) = serde_json::from_value::<SessionUiRecord>(raw) else {
            continue;
        };
        if validate_session_ui_record(&record).is_ok() {
            out.insert(key, record);
        }
    }
    Ok(out)
}

pub(crate) fn deserialize_launch_preferences<'de, D>(
    deserializer: D,
) -> Result<HashMap<String, ProjectLaunchPreference>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt: Option<serde_json::Value> = Option::deserialize(deserializer)?;
    let Some(serde_json::Value::Object(map)) = opt else {
        return Ok(HashMap::new());
    };
    let mut entries: Vec<_> = map.into_iter().collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = HashMap::new();
    for (project_path, raw) in entries {
        if out.len() >= MAX_LAUNCH_PREFERENCES {
            break;
        }
        if validate_project_path_identity(&project_path).is_err() {
            continue;
        }
        let Ok(preference) = serde_json::from_value::<ProjectLaunchPreference>(raw) else {
            continue;
        };
        if validate_project_launch_preference(&preference).is_ok() {
            out.insert(project_path, preference);
        }
    }
    Ok(out)
}

/// 读取指定路径的 projects 状态（注入路径，便于单元测试）
pub(crate) fn get_projects_state_at(path: &Path) -> Result<ProjectsState> {
    #[cfg(all(test, windows))]
    if let Some(result) =
        crate::version_history::windows::files::projects_fixture::read_projects(path)
    {
        return match result? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(ProjectsState::default()),
        };
    }
    if !path.exists() {
        return Ok(ProjectsState::default());
    }
    let content =
        fs::read_to_string(path).with_context(|| format!("Failed to read {}", path.display()))?;
    let state: ProjectsState = serde_json::from_str(&content)
        .with_context(|| format!("Failed to parse {}", path.display()))?;
    Ok(state)
}

/// 获取默认 Claude 选项
pub fn get_default_claude_options() -> Result<DefaultClaudeOptions> {
    let config = get_app_config()?;
    Ok(DefaultClaudeOptions {
        continue_opt: config.default_continue,
        resume: None,
        skip_permissions: config.default_skip_permissions,
        custom_args: config.default_custom_args,
    })
}

/// 保存默认 Claude 选项
pub fn save_default_claude_options(options: DefaultClaudeOptions) -> Result<()> {
    let updates = serde_json::json!({
        "defaultContinue": options.continue_opt,
        "defaultSkipPermissions": options.skip_permissions,
        "defaultCustomArgs": options.custom_args,
    });
    update_app_config(updates)?;
    Ok(())
}

/// 保存最近打开项目
pub fn save_last_project(path: &str) -> Result<()> {
    let updates = serde_json::json!({
        "lastOpenedProject": path,
    });
    update_app_config(updates)?;
    Ok(())
}

/// 获取项目配置
pub fn get_project_config(project_path: &str) -> Result<ProjectConfig> {
    Ok(ProjectConfig {
        basic: read_basic_config(project_path)?,
        mcp: read_mcp_config(project_path)?,
        skills: read_skills_config(project_path)?,
        agents: read_agents_config(project_path)?,
        hooks: read_hooks_config(project_path)?,
    })
}
// ==================== 配置读取辅助函数 ====================

fn read_basic_config(project_path: &str) -> Result<Vec<BasicConfigItem>> {
    let mut result = Vec::new();
    let home = dirs::home_dir().context("Home directory not found")?;

    // 用户级 ~/.claude/settings.json
    let user_settings = home.join(".claude").join("settings.json");
    if user_settings.exists() {
        if let Ok(content) = fs::read_to_string(&user_settings) {
            if let Ok(settings) = serde_json::from_str::<serde_json::Value>(&content) {
                result.push(BasicConfigItem {
                    model: settings
                        .get("model")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    theme: settings
                        .get("theme")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    editor_mode: settings
                        .get("editorMode")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    auto_connect_ide: settings.get("autoConnectIde").and_then(|v| v.as_bool()),
                    permissions: parse_permissions(&settings),
                    env: settings.get("env").cloned(),
                    source: ConfigSource {
                        source_type: "user".to_string(),
                        label: "User".to_string(),
                        path: Some(user_settings.to_string_lossy().to_string()),
                    },
                });
            }
        }
    }

    // 项目级 .claude/settings.json
    let project_settings = PathBuf::from(project_path)
        .join(".claude")
        .join("settings.json");
    if project_settings.exists() {
        if let Ok(content) = fs::read_to_string(&project_settings) {
            if let Ok(settings) = serde_json::from_str::<serde_json::Value>(&content) {
                result.push(BasicConfigItem {
                    model: settings
                        .get("model")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    theme: settings
                        .get("theme")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    editor_mode: settings
                        .get("editorMode")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    auto_connect_ide: settings.get("autoConnectIde").and_then(|v| v.as_bool()),
                    permissions: parse_permissions(&settings),
                    env: settings.get("env").cloned(),
                    source: ConfigSource {
                        source_type: "project".to_string(),
                        label: "Project".to_string(),
                        path: Some(project_settings.to_string_lossy().to_string()),
                    },
                });
            }
        }
    }

    // 本地级 .claude/settings.local.json
    let local_settings = PathBuf::from(project_path)
        .join(".claude")
        .join("settings.local.json");
    if local_settings.exists() {
        if let Ok(content) = fs::read_to_string(&local_settings) {
            if let Ok(settings) = serde_json::from_str::<serde_json::Value>(&content) {
                result.push(BasicConfigItem {
                    model: None,
                    theme: None,
                    editor_mode: None,
                    auto_connect_ide: None,
                    permissions: parse_permissions(&settings),
                    env: settings.get("env").cloned(),
                    source: ConfigSource {
                        source_type: "local".to_string(),
                        label: "Local".to_string(),
                        path: Some(local_settings.to_string_lossy().to_string()),
                    },
                });
            }
        }
    }

    Ok(result)
}

fn parse_permissions(settings: &serde_json::Value) -> Option<PermissionsConfig> {
    settings.get("permissions").map(|p| PermissionsConfig {
        allow: p.get("allow").and_then(|v| v.as_array()).map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(|s| s.to_string())
                .collect()
        }),
        deny: p.get("deny").and_then(|v| v.as_array()).map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(|s| s.to_string())
                .collect()
        }),
    })
}

fn read_mcp_config(project_path: &str) -> Result<Vec<McpServerItem>> {
    let mut result = Vec::new();

    // 项目级 .mcp.json
    let project_mcp = PathBuf::from(project_path).join(".mcp.json");
    if project_mcp.exists() {
        if let Ok(content) = fs::read_to_string(&project_mcp) {
            if let Ok(mcp) = serde_json::from_str::<serde_json::Value>(&content) {
                if let Some(servers) = mcp.get("mcpServers").and_then(|v| v.as_object()) {
                    for (name, config) in servers {
                        result.push(parse_mcp_server(name, config, "project", &project_mcp));
                    }
                }
            }
        }
    }

    // 用户级 ~/.claude.json 的 mcpServers
    let home = dirs::home_dir().context("Home directory not found")?;
    let user_config_path = home.join(".claude.json");
    if user_config_path.exists() {
        if let Ok(content) = fs::read_to_string(&user_config_path) {
            if let Ok(config) = serde_json::from_str::<serde_json::Value>(&content) {
                if let Some(servers) = config.get("mcpServers").and_then(|v| v.as_object()) {
                    for (name, server_config) in servers {
                        result.push(parse_mcp_server(
                            name,
                            server_config,
                            "user",
                            &user_config_path,
                        ));
                    }
                }
            }
        }
    }

    Ok(result)
}

fn parse_mcp_server(
    name: &str,
    config: &serde_json::Value,
    source_type: &str,
    path: &Path,
) -> McpServerItem {
    McpServerItem {
        name: name.to_string(),
        server_type: config
            .get("type")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        command: config
            .get("command")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        args: config.get("args").and_then(|v| v.as_array()).map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(|s| s.to_string())
                .collect()
        }),
        env: config.get("env").cloned(),
        url: config
            .get("url")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        source: ConfigSource {
            source_type: source_type.to_string(),
            label: source_type.to_string(),
            path: Some(path.to_string_lossy().to_string()),
        },
    }
}

fn read_skills_config(project_path: &str) -> Result<Vec<SkillItem>> {
    let mut result = Vec::new();

    // 项目级
    let project_skills_dir = PathBuf::from(project_path).join(".claude").join("skills");
    if project_skills_dir.exists() {
        for entry in fs::read_dir(&project_skills_dir)? {
            let entry = entry?;
            if entry.path().is_dir() {
                let skill_file = entry.path().join("SKILL.md");
                if skill_file.exists() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let description = extract_md_description(&skill_file);
                    result.push(SkillItem {
                        name,
                        description,
                        path: skill_file.to_string_lossy().to_string(),
                        source: ConfigSource {
                            source_type: "project".to_string(),
                            label: "Project".to_string(),
                            path: Some(skill_file.to_string_lossy().to_string()),
                        },
                    });
                }
            }
        }
    }

    // 用户级 ~/.claude/skills/<name>/SKILL.md
    let home = dirs::home_dir().context("Home directory not found")?;
    let user_skills_dir = home.join(".claude").join("skills");
    if user_skills_dir.exists() {
        for entry in fs::read_dir(&user_skills_dir)? {
            let entry = entry?;
            if entry.path().is_dir() {
                let skill_file = entry.path().join("SKILL.md");
                if skill_file.exists() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let description = extract_md_description(&skill_file);
                    result.push(SkillItem {
                        name,
                        description,
                        path: skill_file.to_string_lossy().to_string(),
                        source: ConfigSource {
                            source_type: "user".to_string(),
                            label: "User".to_string(),
                            path: Some(skill_file.to_string_lossy().to_string()),
                        },
                    });
                }
            }
        }
    }

    Ok(result)
}

fn read_agents_config(project_path: &str) -> Result<Vec<AgentItem>> {
    let mut result = Vec::new();

    // 项目级
    let project_agents_dir = PathBuf::from(project_path).join(".claude").join("agents");
    if project_agents_dir.exists() {
        for entry in fs::read_dir(&project_agents_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().map(|e| e == "md").unwrap_or(false) {
                let (name, description, _) = parse_agent_frontmatter(&path).unwrap_or_else(|| {
                    let fallback = path
                        .file_stem()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    (fallback, extract_md_description(&path), None)
                });
                result.push(AgentItem {
                    name,
                    description,
                    path: path.to_string_lossy().to_string(),
                    source: ConfigSource {
                        source_type: "project".to_string(),
                        label: "Project".to_string(),
                        path: Some(path.to_string_lossy().to_string()),
                    },
                });
            }
        }
    }

    // 用户级 ~/.claude/agents/*.md
    let home = dirs::home_dir().context("Home directory not found")?;
    let user_agents_dir = home.join(".claude").join("agents");
    if user_agents_dir.exists() {
        for entry in fs::read_dir(&user_agents_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().map(|e| e == "md").unwrap_or(false) {
                let (name, description, _) = parse_agent_frontmatter(&path).unwrap_or_else(|| {
                    let fallback = path
                        .file_stem()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    (fallback, extract_md_description(&path), None)
                });
                result.push(AgentItem {
                    name,
                    description,
                    path: path.to_string_lossy().to_string(),
                    source: ConfigSource {
                        source_type: "user".to_string(),
                        label: "User".to_string(),
                        path: Some(path.to_string_lossy().to_string()),
                    },
                });
            }
        }
    }

    Ok(result)
}

/// 从文件系统读取 user/project agents，返回 AgentInfo（与 CLI 源码 loadMarkdownFilesForSubdir 一致）
fn read_agents_from_filesystem(project_path: &str) -> Result<Vec<AgentInfo>> {
    let mut agents = Vec::new();

    // 项目级
    let project_agents_dir = PathBuf::from(project_path).join(".claude").join("agents");
    if project_agents_dir.exists() {
        if let Ok(entries) = fs::read_dir(&project_agents_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "md").unwrap_or(false) {
                    let (name, description, model) =
                        parse_agent_frontmatter(&path).unwrap_or_else(|| {
                            let fallback = path
                                .file_stem()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            (fallback, extract_md_description(&path), None)
                        });
                    agents.push(AgentInfo {
                        name: name.clone(),
                        display_name: name.clone(),
                        description,
                        source_type: "project".to_string(),
                        source_label: "Project".to_string(),
                        model,
                        invoke_format: format!("@\"{} (agent)\"", name),
                        enabled: true,
                    });
                }
            }
        }
    }

    // 用户级 ~/.claude/agents/*.md
    let home = dirs::home_dir().context("Home directory not found")?;
    let user_agents_dir = home.join(".claude").join("agents");
    if user_agents_dir.exists() {
        if let Ok(entries) = fs::read_dir(&user_agents_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "md").unwrap_or(false) {
                    let (name, description, model) =
                        parse_agent_frontmatter(&path).unwrap_or_else(|| {
                            let fallback = path
                                .file_stem()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            (fallback, extract_md_description(&path), None)
                        });
                    agents.push(AgentInfo {
                        name: name.clone(),
                        display_name: name.clone(),
                        description,
                        source_type: "user".to_string(),
                        source_label: "User".to_string(),
                        model,
                        invoke_format: format!("@\"{} (agent)\"", name),
                        enabled: true,
                    });
                }
            }
        }
    }

    Ok(agents)
}

fn read_hooks_config(project_path: &str) -> Result<Vec<HookItem>> {
    let mut result = Vec::new();

    let home = dirs::home_dir().context("Home directory not found")?;

    let settings_paths: Vec<(PathBuf, &str)> = vec![
        (home.join(".claude").join("settings.json"), "user"),
        (
            PathBuf::from(project_path)
                .join(".claude")
                .join("settings.json"),
            "project",
        ),
        (
            PathBuf::from(project_path)
                .join(".claude")
                .join("settings.local.json"),
            "local",
        ),
    ];

    for (path, source_type) in settings_paths {
        if path.exists() {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(settings) = serde_json::from_str::<serde_json::Value>(&content) {
                    if let Some(hooks) = settings.get("hooks").and_then(|v| v.as_object()) {
                        for (event, hook_list) in hooks {
                            if let Some(list) = hook_list.as_array() {
                                for hook in list {
                                    result.push(HookItem {
                                        event: event.to_string(),
                                        matcher: hook
                                            .get("matcher")
                                            .and_then(|v| v.as_str())
                                            .map(|s| s.to_string()),
                                        command: hook
                                            .get("command")
                                            .and_then(|v| v.as_str())
                                            .map(|s| s.to_string())
                                            .or_else(|| {
                                                hook.get("hooks")
                                                    .and_then(|h| h.as_array())
                                                    .and_then(|a| a.first())
                                                    .and_then(|h| h.get("command"))
                                                    .and_then(|v| v.as_str())
                                                    .map(|s| s.to_string())
                                            }),
                                        hook_type: hook
                                            .get("type")
                                            .and_then(|v| v.as_str())
                                            .map(|s| s.to_string()),
                                        source: ConfigSource {
                                            source_type: source_type.to_string(),
                                            label: source_type.to_string(),
                                            path: Some(path.to_string_lossy().to_string()),
                                        },
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(result)
}

/// 从 Markdown 提取描述
/// 优先从 YAML frontmatter 的 description 字段读取，其次从正文提取第一行非空非标题内容
pub(crate) fn extract_md_description(path: &Path) -> Option<String> {
    if let Ok(content) = fs::read_to_string(path) {
        let lines = content.lines().collect::<Vec<_>>();

        // 检查是否有 YAML frontmatter
        if lines.first().map(|l| l.trim() == "---") == Some(true) {
            // 在 frontmatter 中查找 description 字段
            for line in lines.iter().skip(1) {
                if line.trim() == "---" {
                    break;
                }
                if let Some(desc) = line.strip_prefix("description:") {
                    let desc = desc.trim();
                    if !desc.is_empty() {
                        return Some(desc.to_string());
                    }
                }
            }
        }

        // 后备：跳过 frontmatter，从正文提取第一行非空非标题
        let mut start = 0;
        if lines.first().map(|l| l.trim() == "---") == Some(true) {
            for (i, line) in lines.iter().skip(1).enumerate() {
                if line.trim() == "---" {
                    start = i + 2;
                    break;
                }
            }
        }

        for line in lines.iter().skip(start) {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with("---") {
                return Some(trimmed.to_string());
            }
        }
    }

    Some("No description".to_string())
}

// ==================== Agent 和 MCP 动态获取 ====================

/// Skill 信息（用于面板显示）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillInfo {
    /// Skill 名称（如 "deploy" 或 "paper-tool:paper-search"）
    pub name: String,
    /// 显示名称（去除前缀）
    #[serde(rename = "displayName")]
    pub display_name: String,
    /// 描述
    pub description: Option<String>,
    /// 来源类型：project、user、plugin
    #[serde(rename = "sourceType")]
    pub source_type: String,
    /// 来源标签
    #[serde(rename = "sourceLabel")]
    pub source_label: String,
    /// 调用格式（如 "/deploy" 或 "/paper-tool:paper-search"）
    #[serde(rename = "invokeFormat")]
    pub invoke_format: String,
    /// 是否启用（仅 user 源可能为 false；project/plugin 始终 true）
    #[serde(rename = "enabled", default = "default_true")]
    pub enabled: bool,
}

/// Plugin 内部 Skill 信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSkill {
    /// Skill 名称（不含 plugin 前缀）
    pub name: String,
    /// 描述
    pub description: Option<String>,
    /// 调用格式
    #[serde(rename = "invokeFormat")]
    pub invoke_format: String,
}

/// Plugin 内部 Agent 信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginAgent {
    /// Agent 名称
    pub name: String,
    /// 描述
    pub description: Option<String>,
    /// 模型（如 haiku、sonnet、inherit）
    pub model: Option<String>,
    /// 调用格式
    #[serde(rename = "invokeFormat")]
    pub invoke_format: String,
}

/// 从 agent .md 文件解析 frontmatter（与 CLI 源码 frontmatterParser.ts + loadAgentsDir.ts 一致）
/// 提取 name、description、model 三个字段
fn parse_agent_frontmatter(path: &Path) -> Option<(String, Option<String>, Option<String>)> {
    let content = fs::read_to_string(path).ok()?;
    let lines: Vec<&str> = content.lines().collect();

    if lines.first().map(|l| l.trim()) != Some("---") {
        return None;
    }

    let mut end_idx = None;
    for (i, line) in lines.iter().enumerate().skip(1) {
        if line.trim() == "---" {
            end_idx = Some(i);
            break;
        }
    }
    let end_idx = end_idx?;

    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut model: Option<String> = None;

    for line in lines.iter().take(end_idx).skip(1) {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("name:") {
            let val = val.trim();
            if !val.is_empty() {
                name = Some(val.to_string());
            }
        } else if let Some(val) = trimmed.strip_prefix("description:") {
            let val = val.trim();
            if !val.is_empty() {
                description = Some(val.to_string());
            }
        } else if let Some(val) = trimmed.strip_prefix("model:") {
            let val = val.trim();
            if !val.is_empty() {
                model = Some(val.to_string());
            }
        }
    }

    // name 是必需字段（与源码 parseAgentFromMarkdown 一致）
    name.map(|n| (n, description, model))
}

/// 从 SKILL.md 文件解析 frontmatter 中的 description（与 CLI 源码 loadSkillsDir.ts 一致）
/// 优先取 frontmatter description，后备取正文第一行非空非标题
pub(crate) fn parse_skill_description(path: &Path) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    let lines: Vec<&str> = content.lines().collect();

    if lines.first().map(|l| l.trim()) == Some("---") {
        let mut end_idx = None;
        for (i, line) in lines.iter().enumerate().skip(1) {
            if line.trim() == "---" {
                end_idx = Some(i);
                break;
            }
        }

        if let Some(end) = end_idx {
            // 从 frontmatter 提取 description
            for line in lines.iter().take(end).skip(1) {
                let trimmed = line.trim();
                if let Some(val) = trimmed.strip_prefix("description:") {
                    let val = val.trim();
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }

            // 后备：跳过 frontmatter，从正文提取第一行非空非标题
            let start = end + 1;
            for line in lines.iter().skip(start) {
                let trimmed = line.trim();
                if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with("---") {
                    return Some(trimmed.to_string());
                }
            }
        }
    } else {
        // 无 frontmatter，从正文提取
        for line in lines.iter() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with("---") {
                return Some(trimmed.to_string());
            }
        }
    }

    Some("No description".to_string())
}

/// Agent 信息（用于面板显示）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentInfo {
    /// Agent 名称（如 "code-reviewer" 或 "paper-tool:paper-search"）
    pub name: String,
    /// 显示名称（去除前缀）
    #[serde(rename = "displayName")]
    pub display_name: String,
    /// 描述
    pub description: Option<String>,
    /// 来源类型：builtin、plugin、user、project
    #[serde(rename = "sourceType")]
    pub source_type: String,
    /// 来源标签
    #[serde(rename = "sourceLabel")]
    pub source_label: String,
    /// 模型（如 haiku、sonnet、inherit）
    pub model: Option<String>,
    /// 调用格式（如 "@agent-code-reviewer" 或 "@agent-paper-tool:paper-search"）
    #[serde(rename = "invokeFormat")]
    pub invoke_format: String,
    /// 是否启用（仅 user 源可能为 false；其他始终 true）
    #[serde(rename = "enabled", default = "default_true")]
    pub enabled: bool,
}

/// MCP Server 信息（用于面板显示）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerInfo {
    /// Server 名称
    pub name: String,
    /// 显示名称（去除 plugin: 前缀）
    #[serde(rename = "displayName")]
    pub display_name: String,
    /// 描述
    pub description: Option<String>,
    /// 来源类型：builtin、plugin、user、project、local
    #[serde(rename = "sourceType")]
    pub source_type: String,
    /// 来源标签
    #[serde(rename = "sourceLabel")]
    pub source_label: String,
    /// 类型：stdio、http、sse
    #[serde(rename = "serverType")]
    pub server_type: Option<String>,
    /// 连接状态
    pub status: Option<String>,
    /// URL（HTTP/SSE server）
    pub url: Option<String>,
    /// 命令（stdio server 可执行文件名）
    pub command: Option<String>,
    /// 命令参数（stdio server）
    pub args: Option<Vec<String>>,
    /// 可用的 prompts 列表
    pub prompts: Vec<McpPromptInfo>,
    /// 是否启用（仅 user 源可能为 false；其他始终 true）
    #[serde(rename = "enabled", default = "default_true")]
    pub enabled: bool,
}

/// MCP Prompt 信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpPromptInfo {
    /// Prompt 名称
    pub name: String,
    /// 描述
    pub description: Option<String>,
    /// 调用格式（如 "/mcp__github__list_prs"）
    #[serde(rename = "invokeFormat")]
    pub invoke_format: String,
}

/// 获取所有 Agents（包括 plugin、user、project）
/// 与 CLI 源码 loadAgentsDir.ts 一致：从 .md 文件 frontmatter 解析 name/description/model
pub fn get_all_agents(project_path: &str) -> Result<Vec<AgentInfo>> {
    let mut agents = Vec::new();

    // 1. 从 plugins 获取 plugin agents（被禁用的 plugin 跳过：其子项不在侧边栏展示）
    let plugins = get_all_plugins(project_path)?;
    for plugin in &plugins {
        if !plugin.enabled {
            continue;
        }
        if let Some(plugin_agents) = &plugin.agents {
            for agent in plugin_agents {
                agents.push(AgentInfo {
                    name: format!("{}:{}", plugin.name, agent.name),
                    display_name: agent.name.clone(),
                    description: agent.description.clone(),
                    source_type: "plugin".to_string(),
                    source_label: format!("Plugin · {}", plugin.name),
                    model: agent.model.clone(),
                    invoke_format: agent.invoke_format.clone(),
                    enabled: true,
                });
            }
        }
    }

    // 2. 从文件系统读取 user 和 project agents（与 CLI 源码 loadMarkdownFilesForSubdir 一致）
    let user_project_agents = read_agents_from_filesystem(project_path)?;
    for agent in user_project_agents {
        agents.push(agent);
    }

    Ok(agents)
}

/// 获取所有 Skills（包括 project、user、plugin）
/// 与 CLI 源码 loadSkillsDir.ts 一致：从 skills/name/SKILL.md frontmatter 解析 description
pub fn get_all_skills(project_path: &str) -> Result<Vec<SkillInfo>> {
    let mut skills = Vec::new();

    // 1. 从项目目录读取 skills（与源码 loadSkillsFromSkillsDir 一致：只支持 dir/SKILL.md 格式）
    let project_skills_dir = PathBuf::from(project_path).join(".claude").join("skills");
    if project_skills_dir.exists() {
        if let Ok(entries) = fs::read_dir(&project_skills_dir) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    let skill_file = entry.path().join("SKILL.md");
                    if skill_file.exists() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let description = parse_skill_description(&skill_file);
                        skills.push(SkillInfo {
                            name: name.clone(),
                            display_name: name.clone(),
                            description,
                            source_type: "project".to_string(),
                            source_label: "Project".to_string(),
                            invoke_format: format!("/{}", name),
                            enabled: true,
                        });
                    }
                }
            }
        }
    }

    // 2. 从用户目录读取 skills
    let home = dirs::home_dir().context("Home directory not found")?;
    let user_skills_dir = home.join(".claude").join("skills");
    if user_skills_dir.exists() {
        if let Ok(entries) = fs::read_dir(&user_skills_dir) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    let skill_file = entry.path().join("SKILL.md");
                    if skill_file.exists() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let description = parse_skill_description(&skill_file);
                        skills.push(SkillInfo {
                            name: name.clone(),
                            display_name: name.clone(),
                            description,
                            source_type: "user".to_string(),
                            source_label: "User".to_string(),
                            invoke_format: format!("/{}", name),
                            enabled: true,
                        });
                    }
                }
            }
        }
    }

    // 3. 从 plugins 获取 skills（被禁用的 plugin 跳过：其子项不在侧边栏展示）
    let plugins = get_all_plugins(project_path)?;
    for plugin in plugins {
        if !plugin.enabled {
            continue;
        }
        if let Some(plugin_skills) = plugin.skills {
            for skill in plugin_skills {
                let full_name = skill
                    .invoke_format
                    .strip_prefix('/')
                    .unwrap_or(&skill.invoke_format);
                skills.push(SkillInfo {
                    name: full_name.to_string(),
                    display_name: skill.name.clone(),
                    description: skill.description,
                    source_type: "plugin".to_string(),
                    source_label: format!(
                        "Plugin · {}",
                        full_name.split(':').next().unwrap_or(&skill.name)
                    ),
                    invoke_format: skill.invoke_format,
                    enabled: true,
                });
            }
        }
    }

    Ok(skills)
}

/// 获取所有 MCP Servers（直接读配置文件 + plugin，不依赖 claude mcp list）
pub fn get_all_mcp_servers(project_path: &str) -> Result<Vec<McpServerInfo>> {
    let mut servers: Vec<McpServerInfo> = Vec::new();
    let mut seen_names = std::collections::HashSet::new();

    // 收集所有源（按优先级从低到高：plugin → user → project → local）
    // 1. Plugin scope: 从 plugin 列表加载 MCP servers（被禁用的 plugin 跳过：其子项不在侧边栏展示）
    if let Ok(plugins) = get_all_plugins(project_path) {
        for plugin in &plugins {
            if !plugin.enabled {
                continue;
            }
            if let Some(mcp_value) = &plugin.mcp_servers {
                // plugin .mcp.json 格式：直接是 server 映射（不需要 mcpServers 包装）
                // 也可能是带 mcpServers 包装的对象
                let mcp_obj = if let Some(wrapped) =
                    mcp_value.get("mcpServers").and_then(|v| v.as_object())
                {
                    wrapped
                } else if let Some(direct) = mcp_value.as_object() {
                    // 直接映射格式（plugin .mcp.json 常见格式）
                    // 排除看起来像配置包装的字段
                    direct
                } else {
                    continue;
                };

                for (server_name, config) in mcp_obj {
                    // plugin server 名称为 "plugin:{plugin_name}:{server_name}"
                    let full_name = format!("plugin:{}:{}", plugin.name, server_name);
                    let display_name = server_name.clone();

                    // 注入 CLAUDE_PLUGIN_ROOT 环境变量
                    let mut plugin_env = HashMap::new();
                    plugin_env.insert(
                        "CLAUDE_PLUGIN_ROOT".to_string(),
                        plugin.install_path.clone(),
                    );

                    if let Some(mut info) =
                        parse_mcp_server_entry(&full_name, config, "plugin", Some(&plugin_env))
                    {
                        info.display_name = display_name;
                        if seen_names.insert(full_name.clone()) {
                            servers.push(info);
                        } else if let Some(existing) =
                            servers.iter_mut().find(|s| s.name == full_name)
                        {
                            *existing = info;
                        }
                    }
                }
            }
        }
    }

    // 2-4. 配置文件来源
    let sources = collect_mcp_config_sources(project_path);

    for (path, scope) in &sources {
        if let Ok(content) = fs::read_to_string(path) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                let mcp_obj = json.get("mcpServers").and_then(|v| v.as_object());
                if let Some(mcp_obj) = mcp_obj {
                    for (name, config) in mcp_obj {
                        if let Some(info) = parse_mcp_server_entry(name, config, scope, None) {
                            if seen_names.insert(name.clone()) {
                                servers.push(info);
                            } else {
                                // 同名 server：高优先级覆盖低优先级
                                if let Some(existing) = servers.iter_mut().find(|s| s.name == *name)
                                {
                                    *existing = info;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(servers)
}

/// 收集 MCP 配置文件路径和对应 scope
fn collect_mcp_config_sources(project_path: &str) -> Vec<(PathBuf, String)> {
    let mut sources = Vec::new();

    // 1. User scope: ~/.claude.json
    if let Some(home) = dirs::home_dir() {
        sources.push((home.join(".claude.json"), "user".to_string()));
    }

    // 2. Project scope: 从项目目录向上查找所有 .mcp.json（子目录覆盖父目录）
    let project_mcp_files = walk_up_find_mcp_jsons(project_path);
    for path in project_mcp_files {
        sources.push((path, "project".to_string()));
    }

    // 3. Local scope: {project_path}/.claude/settings.json
    let local_settings = PathBuf::from(project_path)
        .join(".claude")
        .join("settings.json");
    sources.push((local_settings, "local".to_string()));

    sources
}

/// 从项目目录向上遍历查找所有 .mcp.json（父目录先、子目录后，后者覆盖前者）
fn walk_up_find_mcp_jsons(start_dir: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let start = PathBuf::from(start_dir);

    let mut current = start.as_path();
    loop {
        let mcp_json = current.join(".mcp.json");
        if mcp_json.exists() {
            paths.push(mcp_json);
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent,
            _ => break,
        }
    }

    // 反转：父目录在前，子目录在后（子目录覆盖父目录）
    paths.reverse();
    paths
}

/// 展开字符串中的 ${VAR} 和 ${VAR:-default} 环境变量
pub(crate) fn expand_env_vars(s: &str, extra_env: Option<&HashMap<String, String>>) -> String {
    let mut result = s.to_string();
    // 反复匹配 ${...} 模式
    while let Some(start) = result.find("${") {
        if let Some(end) = result[start + 2..].find('}') {
            let expr = &result[start + 2..start + 2 + end];
            let (var_name, default) = if let Some(colon_pos) = expr.find(":-") {
                (&expr[..colon_pos], Some(&expr[colon_pos + 2..]))
            } else {
                (expr, None)
            };

            let value = extra_env
                .and_then(|e| e.get(var_name))
                .cloned()
                .or_else(|| std::env::var(var_name).ok())
                .or_else(|| default.map(|d| d.to_string()));

            match value {
                Some(v) => {
                    result.replace_range(start..start + 2 + end + 1, &v);
                }
                None => {
                    // 变量未找到，保留原样
                    break;
                }
            }
        } else {
            break;
        }
    }
    result
}
/// 解析单个 MCP server 配置条目
pub(crate) fn parse_mcp_server_entry(
    name: &str,
    config: &serde_json::Value,
    scope: &str,
    extra_env: Option<&HashMap<String, String>>,
) -> Option<McpServerInfo> {
    let obj = config.as_object()?;

    // 解析 command（可执行文件名），展开环境变量
    let command = obj
        .get("command")
        .and_then(|v| v.as_str())
        .map(|s| expand_env_vars(s, extra_env));

    // 解析 args（数组），展开环境变量
    let args = obj.get("args").and_then(|v| v.as_array()).map(|arr| {
        arr.iter()
            .filter_map(|v| v.as_str().map(|s| expand_env_vars(s, extra_env)))
            .collect()
    });

    // 解析 url，展开环境变量
    let url = obj
        .get("url")
        .and_then(|v| v.as_str())
        .map(|s| expand_env_vars(s, extra_env));

    // 推断 server type
    let server_type = infer_server_type(config);

    let display_name = if scope == "plugin" {
        name.split(':').next_back().unwrap_or(name).to_string()
    } else {
        name.to_string()
    };

    Some(McpServerInfo {
        name: name.to_string(),
        display_name,
        description: None,
        source_type: scope.to_string(),
        source_label: capitalize_scope(scope),
        server_type: Some(server_type),
        status: None,
        url,
        command,
        args,
        prompts: Vec::new(),
        enabled: true,
    })
}

/// 推断 MCP server 类型（与 Claude Code CLI 一致）
pub(crate) fn infer_server_type(config: &serde_json::Value) -> String {
    let obj = match config.as_object() {
        Some(o) => o,
        None => return "stdio".to_string(),
    };

    // 显式 type 字段
    if let Some(type_val) = obj.get("type").and_then(|v| v.as_str()) {
        return match type_val {
            "sse" => "sse".to_string(),
            "http" => "http".to_string(),
            "ws" => "ws".to_string(),
            _ => type_val.to_string(),
        };
    }

    // 有 command 字段 → stdio
    if obj.contains_key("command") {
        return "stdio".to_string();
    }

    // 有 url 字段 → 默认 http
    if obj.contains_key("url") {
        return "http".to_string();
    }

    "stdio".to_string()
}

/// 转换 scope 为显示标签
fn capitalize_scope(scope: &str) -> String {
    match scope {
        "plugin" => "Plugin".to_string(),
        "managed" => "Managed".to_string(),
        "local" => "Local".to_string(),
        "user" => "User".to_string(),
        "project" => "Project".to_string(),
        _ => scope.to_string(),
    }
}

/// 执行 claude 命令并获取输出（设置 git-bash 环境）
fn run_claude_command(args: &str) -> Result<String> {
    // Windows 上需要设置 git-bash 环境
    let mut cmd = std::process::Command::new("claude");
    cmd.args(args.split_whitespace());

    // 设置 git-bash 环境
    if cfg!(target_os = "windows") {
        // 尝试从环境变量获取
        if let Ok(git_bash_path) = std::env::var("CLAUDE_CODE_GIT_BASH_PATH") {
            if Path::new(&git_bash_path).exists() {
                cmd.env("CLAUDE_CODE_GIT_BASH_PATH", git_bash_path);
            }
        } else {
            // 检测 git-bash 路径
            let git_bash_path = detect_git_bash_path();
            if let Some(path) = git_bash_path {
                cmd.env("CLAUDE_CODE_GIT_BASH_PATH", path);
            }
        }
    }

    // Windows 上禁止子进程创建控制台窗口
    crate::platform::configure_command(&mut cmd);

    let output = cmd.output().context("Failed to run claude command")?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        // 即使失败也返回输出，可能包含有用信息
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }
}

/// 检测 Git Bash 路径（Windows）
fn detect_git_bash_path() -> Option<String> {
    if !cfg!(target_os = "windows") {
        return None;
    }

    let git_path = crate::platform::find_executable("git")?;
    let parent = Path::new(&git_path).parent()?;
    let bash_path = parent.join("bash.exe");

    if bash_path.exists() {
        Some(bash_path.to_string_lossy().to_string())
    } else {
        None
    }
}

/// 解析 claude agents list 输出
#[cfg(test)]
pub(crate) fn parse_agents_list_output(output: &str, agents: &mut Vec<AgentInfo>) {
    // 输出格式示例：
    // Plugin agents:
    //   paper-tool:paper-search · inherit
    // Built-in agents:
    //   claude-code-guide · haiku
    //   Explore · haiku
    //   general-purpose · inherit
    //   Plan · inherit
    //   statusline-setup · sonnet

    let mut current_section = "";

    for line in output.lines() {
        let trimmed = line.trim();

        if trimmed.starts_with("Plugin agents:") {
            current_section = "plugin";
            continue;
        }
        if trimmed.starts_with("Built-in agents:") {
            current_section = "builtin";
            continue;
        }
        if trimmed.starts_with("User agents:") {
            current_section = "user";
            continue;
        }
        if trimmed.starts_with("Project agents:") {
            current_section = "project";
            continue;
        }

        // 解析 agent 行：name · model
        if trimmed.starts_with("·") || trimmed.is_empty() || !trimmed.contains("·") {
            continue;
        }

        let parts: Vec<&str> = trimmed.splitn(2, '·').collect();
        if parts.len() == 2 {
            let name = parts[0].trim();
            let model = parts[1].trim();

            // 调用格式：@"name (agent)" 或 @"plugin:agent (agent)"
            let invoke_format = format!("@\"{} (agent)\"", name);

            // 显示名称：去除前缀
            let display_name = if name.contains(':') {
                name.split(':').next_back().unwrap_or(name)
            } else {
                name
            };

            let source_label = if current_section == "plugin" {
                "Plugin"
            } else if current_section == "builtin" {
                "Built-in"
            } else {
                current_section
            };

            agents.push(AgentInfo {
                name: name.to_string(),
                display_name: display_name.to_string(),
                description: None,
                source_type: current_section.to_string(),
                source_label: source_label.to_string(),
                model: Some(model.to_string()),
                invoke_format,
                enabled: true,
            });
        }
    }
}

// ==================== Plugin 信息获取 ====================

/// Plugin 信息（用于面板显示）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    /// Plugin ID（如 "paper-tool@orczh"）
    pub id: String,
    /// 显示名称（去除 @publisher 后缀）
    pub name: String,
    /// 版本
    pub version: String,
    /// 作用域：user、project
    pub scope: String,
    /// 是否启用
    pub enabled: bool,
    /// 安装路径（修正后的有效路径）
    #[serde(rename = "installPath")]
    pub install_path: String,
    /// 安装时间
    #[serde(rename = "installedAt")]
    pub installed_at: Option<String>,
    /// 最后更新时间
    #[serde(rename = "lastUpdated")]
    pub last_updated: Option<String>,
    /// 项目路径（仅 project scope）
    #[serde(rename = "projectPath")]
    pub project_path: Option<String>,
    /// Plugin 提供的 skills（详细列表）
    pub skills: Option<Vec<PluginSkill>>,
    /// Plugin 提供的 agents（详细列表）
    pub agents: Option<Vec<PluginAgent>>,
    /// Plugin 提供的 MCP servers
    #[serde(rename = "mcpServers")]
    pub mcp_servers: Option<serde_json::Value>,
}

/// CLI 返回的 Plugin JSON 结构
#[derive(Debug, Clone, Deserialize)]
struct CliPluginInfo {
    id: String,
    version: String,
    scope: String,
    enabled: bool,
    #[serde(rename = "installPath")]
    install_path: String,
    #[serde(rename = "installedAt")]
    installed_at: Option<String>,
    #[serde(rename = "lastUpdated")]
    last_updated: Option<String>,
    #[serde(rename = "projectPath")]
    project_path: Option<String>,
    #[serde(rename = "mcpServers")]
    mcp_servers: Option<serde_json::Value>,
}

/// 获取所有 Plugins（使用 CLI 命令），包含内部 skills/agents
pub fn get_all_plugins(project_path: &str) -> Result<Vec<PluginInfo>> {
    // 使用 CLI 命令获取 plugin 信息
    let output = run_claude_command("plugins list --json")?;
    let cli_plugins: Vec<CliPluginInfo> =
        serde_json::from_str(&output).context("Failed to parse plugins list JSON")?;

    let mut plugins = Vec::new();

    for cli_plugin in cli_plugins {
        // 过滤当前项目相关的 plugins
        let is_relevant = if cli_plugin.scope == "user" {
            true
        } else if cli_plugin.scope == "project" {
            cli_plugin
                .project_path
                .as_ref()
                .map(|p| p == project_path)
                .unwrap_or(false)
        } else {
            false
        };

        if !is_relevant {
            continue;
        }

        // Plugin 名称（去除 @publisher）
        let plugin_name = cli_plugin.id.split('@').next().unwrap_or(&cli_plugin.id);

        // 验证/修正 install_path
        let valid_path = find_valid_plugin_path(&cli_plugin.install_path, &cli_plugin.id);

        if valid_path.is_none() {
            log::warn!(
                "Plugin {} install path not valid: {}",
                cli_plugin.id,
                cli_plugin.install_path
            );
            continue;
        }

        let install_path = valid_path.unwrap();

        // 解析内部 skills 和 agents
        let plugin_skills = parse_plugin_skills(&install_path, plugin_name);
        let plugin_agents = parse_plugin_agents(&install_path, plugin_name);

        // 读取 mcpServers（优先从 CLI 输出，后备从文件读取）
        let mcp_servers = cli_plugin
            .mcp_servers
            .clone()
            .or_else(|| read_plugin_mcp_servers(&install_path));

        plugins.push(PluginInfo {
            id: cli_plugin.id.clone(),
            name: plugin_name.to_string(),
            version: cli_plugin.version.clone(),
            scope: cli_plugin.scope.clone(),
            enabled: cli_plugin.enabled,
            install_path: install_path.clone(),
            installed_at: cli_plugin.installed_at.clone(),
            last_updated: cli_plugin.last_updated.clone(),
            project_path: cli_plugin.project_path.clone(),
            skills: plugin_skills,
            agents: plugin_agents,
            mcp_servers,
        });
    }

    Ok(plugins)
}

/// 查找有效的 plugin 安装路径
/// 查找链路（与 Claude CLI 源码 pluginLoader.ts 一致）：
/// 1. cache 路径（installPath）存在 → 直接使用（cache-only 模式）
/// 2. 不存在 → 回退到 marketplace source 路径（full loader 模式）
///
/// Claude CLI 源码中，source 为相对路径字符串的插件（本地 directory marketplace），
/// 即使在 cache-only 模式下也是直接从 marketplaceInstallLocation + source 解析，
/// 不依赖 installPath。只有 source 为对象（npm/github/url）的插件才依赖 installPath。
pub(crate) fn find_valid_plugin_path(original_path: &str, plugin_id: &str) -> Option<String> {
    // Step 1: cache 路径存在
    let original = PathBuf::from(original_path);
    if original.exists() {
        return Some(original_path.to_string());
    }

    // Step 2: 回退到 marketplace source 路径
    resolve_marketplace_plugin_path(plugin_id)
}

/// 从 known_marketplaces.json + marketplace.json 解析 plugin 的实际路径
/// plugin_id 格式: "paper-tool@orczh" → 找 orczh marketplace → 找 paper-tool 的 source
pub(crate) fn resolve_marketplace_plugin_path(plugin_id: &str) -> Option<String> {
    let home = dirs::home_dir()?;
    resolve_marketplace_plugin_path_at(&home, plugin_id)
}

/// 从指定 home 目录解析 marketplace 插件路径，供测试隔离本机 Claude 配置。
pub(crate) fn resolve_marketplace_plugin_path_at(home: &Path, plugin_id: &str) -> Option<String> {
    let marketplaces_file = home
        .join(".claude")
        .join("plugins")
        .join("known_marketplaces.json");

    if !marketplaces_file.exists() {
        return None;
    }

    // 解析 plugin_id: "paper-tool@orczh" → ("paper-tool", "orczh")
    let parts: Vec<&str> = plugin_id.split('@').collect();
    if parts.len() != 2 {
        return None;
    }
    let plugin_name = parts[0];
    let marketplace_name = parts[1];

    // 读取 known_marketplaces.json
    let content = fs::read_to_string(&marketplaces_file).ok()?;
    let marketplaces: serde_json::Value = serde_json::from_str(&content).ok()?;

    let marketplace = marketplaces.get(marketplace_name)?;
    let install_location = marketplace.get("installLocation")?.as_str()?;

    // 读取 marketplace.json
    let marketplace_json = PathBuf::from(install_location)
        .join(".claude-plugin")
        .join("marketplace.json");

    if !marketplace_json.exists() {
        return None;
    }

    let mp_content = fs::read_to_string(&marketplace_json).ok()?;
    let mp_data: serde_json::Value = serde_json::from_str(&mp_content).ok()?;

    // 在 plugins 数组中找匹配的 plugin
    let plugins = mp_data.get("plugins")?.as_array()?;
    for plugin in plugins {
        if plugin.get("name").and_then(|n| n.as_str()) == Some(plugin_name) {
            // source 可以是字符串 "./paper-tool" 或对象 {"source": "url", "url": "..."}
            if let Some(source_str) = plugin.get("source").and_then(|s| s.as_str()) {
                let resolved = PathBuf::from(install_location).join(source_str);
                if resolved.exists() {
                    return Some(resolved.to_string_lossy().to_string());
                }
            } else if let Some(source_obj) = plugin.get("source").and_then(|s| s.as_object()) {
                // 对象格式: {"source": "./plugins/frontend-design"} 或 {"source": "url", "url": "..."}
                if let Some(path) = source_obj.get("source").and_then(|s| s.as_str()) {
                    let resolved = PathBuf::from(install_location).join(path);
                    if resolved.exists() {
                        return Some(resolved.to_string_lossy().to_string());
                    }
                }
            }
        }
    }

    None
}

/// 读取 plugin 的 MCP servers 配置（从 .mcp.json）
fn read_plugin_mcp_servers(install_path: &str) -> Option<serde_json::Value> {
    // 先尝试读取 .mcp.json（plugin 标准位置）
    let mcp_file = PathBuf::from(install_path).join(".mcp.json");
    if mcp_file.exists() {
        if let Ok(content) = fs::read_to_string(&mcp_file) {
            if let Ok(config) = serde_json::from_str::<serde_json::Value>(&content) {
                // .mcp.json 直接是 servers 的映射，不需要 mcpServers 包装
                return Some(config);
            }
        }
    }

    // 后备：读取 .claude-plugin/plugin.json
    let plugin_config = PathBuf::from(install_path)
        .join(".claude-plugin")
        .join("plugin.json");
    if plugin_config.exists() {
        if let Ok(content) = fs::read_to_string(&plugin_config) {
            if let Ok(config) = serde_json::from_str::<serde_json::Value>(&content) {
                return config.get("mcpServers").cloned();
            }
        }
    }
    None
}

/// 解析 plugin 目录中的 skills
/// 解析 plugin 目录中的 skills（从 SKILL.md frontmatter 提取 description，与 CLI 源码一致）
fn parse_plugin_skills(install_path: &str, plugin_name: &str) -> Option<Vec<PluginSkill>> {
    let skills_dir = PathBuf::from(install_path).join("skills");
    if !skills_dir.exists() {
        return None;
    }

    let mut skills = Vec::new();
    if let Ok(entries) = fs::read_dir(&skills_dir) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                let skill_file = entry.path().join("SKILL.md");
                if skill_file.exists() {
                    let skill_name = entry.file_name().to_string_lossy().to_string();
                    let description = parse_skill_description(&skill_file);
                    skills.push(PluginSkill {
                        name: skill_name.clone(),
                        description,
                        invoke_format: format!("/{}:{}", plugin_name, skill_name),
                    });
                }
            }
        }
    }

    if skills.is_empty() {
        None
    } else {
        Some(skills)
    }
}

/// 解析 plugin 目录中的 agents（从 .md 文件 frontmatter 提取，与 CLI 源码一致）
fn parse_plugin_agents(install_path: &str, plugin_name: &str) -> Option<Vec<PluginAgent>> {
    let agents_dir = PathBuf::from(install_path).join("agents");
    if !agents_dir.exists() {
        return None;
    }

    let mut agents = Vec::new();
    if let Ok(entries) = fs::read_dir(&agents_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "md").unwrap_or(false) {
                if let Some((name, description, model)) = parse_agent_frontmatter(&path) {
                    agents.push(PluginAgent {
                        name: name.clone(),
                        description,
                        model,
                        invoke_format: format!("@\"{}:{} (agent)\"", plugin_name, name),
                    });
                }
            }
        }
    }

    if agents.is_empty() {
        None
    } else {
        Some(agents)
    }
}

/// 原子写 JSON：先完整写入并 flush `.tmp`，再原子替换目标（pub(crate) 供测试导入）。
/// Windows 使用 `ReplaceFileW`，POSIX 使用覆盖语义的 `rename`；替换失败时保留原目标。
pub(crate) fn write_json_atomic(path: &Path, value: &serde_json::Value) -> Result<()> {
    let content = serde_json::to_string_pretty(value)?;
    write_bytes_atomic(path, content.as_bytes())?;
    Ok(())
}

/// 原子写字节：完整写入并 flush `.tmp` 后原子替换目标；替换失败时保留原目标。
pub(crate) fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(all(test, windows))]
    if let Some(result) =
        crate::version_history::windows::files::projects_fixture::write_projects(path, bytes)
    {
        return result;
    }
    let tmp = path.with_extension("json.tmp");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    replace_file_atomic(&tmp, path)
        .map_err(|e| io::Error::other(format!("atomic replace failed: {e:#}")))
}

pub(crate) fn replace_file_atomic(tmp: &Path, path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{
            ReplaceFileW, REPLACEFILE_IGNORE_ACL_ERRORS, REPLACEFILE_WRITE_THROUGH,
        };

        if path.exists() {
            let target: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let replacement: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
            unsafe {
                ReplaceFileW(
                    PCWSTR(target.as_ptr()),
                    PCWSTR(replacement.as_ptr()),
                    PCWSTR::null(),
                    REPLACEFILE_IGNORE_ACL_ERRORS | REPLACEFILE_WRITE_THROUGH,
                    None,
                    None,
                )
            }
            .with_context(|| "Failed to atomically replace target with .tmp file")?;
            return Ok(());
        }
    }
    fs::rename(tmp, path).with_context(|| "Failed to rename .tmp to target")?;
    Ok(())
}

// ---------- 多实例 stale-write 修复：独立 lock 文件 + std File::lock ----------

/// lock 文件路径（永久存在、永不 rename/delete 的同步对象）。
/// 数据文件 projects.json 可随意 tmp+rename 替换；锁绑定本文件的 handle。
pub(crate) fn lock_file_path() -> Result<PathBuf> {
    get_gui_config_dir().map(|d| d.join("projects.json.lock"))
}

/// 便捷：返回 (数据文件路径, lock 文件路径)
pub(crate) fn data_and_lock_paths() -> Result<(PathBuf, PathBuf)> {
    #[cfg(all(test, windows))]
    if let Some(result) = crate::version_history::windows::files::projects_fixture::paths() {
        return Ok(result?);
    }
    Ok((get_projects_state_path()?, lock_file_path()?))
}

/// 锁竞争判断：兼容标准库 WouldBlock 及 Unix/Windows 的平台原始错误码。
pub(crate) fn is_lock_contention(e: &io::Error) -> bool {
    match e.raw_os_error() {
        Some(33) => true,            // Windows ERROR_LOCK_VIOLATION
        Some(13) => true,            // EACCES
        Some(11) | Some(35) => true, // EAGAIN / EWOULDBLOCK
        _ => e.kind() == io::ErrorKind::WouldBlock,
    }
}

/// 有界获取锁：try_lock + 20ms 退避，达 timeout 返 Err（不无限阻塞，防挂起实例冻结所有写）。
pub(crate) fn acquire_lock(file: &File, exclusive: bool, timeout: Duration) -> Result<()> {
    acquire_lock_with_label(file, exclusive, timeout, "projects.json")
}

/// 使用调用方资源标签有界获取文件锁，避免不同状态文件共享错误文案。
pub(crate) fn acquire_lock_with_label(
    file: &File,
    exclusive: bool,
    timeout: Duration,
    resource_label: &str,
) -> Result<()> {
    acquire_lock_with_label_while(file, exclusive, timeout, resource_label, &|| false)
}

fn acquire_lock_with_label_while(
    file: &File,
    exclusive: bool,
    timeout: Duration,
    resource_label: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        if cancelled() {
            bail!("projects state read cancelled");
        }
        let r = if exclusive {
            file.try_lock()
        } else {
            file.try_lock_shared()
        };
        match r {
            Ok(()) => return Ok(()),
            Err(e) => {
                // std 的 try_lock 返回 TryLockError（WouldBlock / Error(io::Error)），
                // 转为 io::Error 后统一喂给 is_lock_contention（WouldBlock→ErrorKind，
                // LOCK_VIOLATION/EAGAIN/EACCES 经 Error 分支保留 raw_os_error）。
                let io_err = io::Error::from(e);
                if is_lock_contention(&io_err) {
                    if Instant::now() >= deadline {
                        bail!("{resource_label} lock timeout（另一实例可能无响应）");
                    }
                    std::thread::sleep(Duration::from_millis(20));
                } else {
                    return Err(io_err).with_context(|| format!("{resource_label} lock 获取失败"));
                }
            }
        }
    }
}

/// 确保父目录存在（lock 文件首次创建时用）。
fn ensure_parent(p: &Path) -> Result<()> {
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

/// 确定性 canonicalize：合并 legacy 等价键（pin/archive/displayNames 全部 normalized 存储）。
/// 幂等。displayNames 同 canonical key 冲突 → 保留原始 key 字典序最小的值（确定性）。
pub(crate) fn canonicalize_state(s: &mut ProjectsState) {
    // pinned：normalize + 去重
    let mut seen: HashSet<String> = HashSet::new();
    s.pinned_projects = s
        .pinned_projects
        .iter()
        .map(|p| normalize_path_str(p))
        .filter(|p| seen.insert(p.clone()))
        .collect();

    // archivedSessions：key normalize 合并，sessionId 去重
    // （HashMap drain 顺序非确定，先按原始 key 排序保证确定性输出，
    //   与 displayNames「原始 key 字典序最小」原则一致）
    let mut entries: Vec<(String, Vec<String>)> = s.archived_sessions.drain().collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut merged: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (k, v) in entries {
        let nk = normalize_path_str(&k);
        let arr = merged.entry(nk).or_default();
        for id in v {
            if !arr.contains(&id) {
                arr.push(id);
            }
        }
    }
    s.archived_sessions = merged.into_iter().collect();

    // displayNames：key normalize；冲突保留原始 key 字典序最小者的值
    let mut ordered: Vec<(String, String, String)> = s
        .display_names
        .iter()
        .map(|(k, v)| (normalize_path_str(k), v.clone(), k.clone()))
        .collect();
    ordered.sort_by(|a, b| a.2.cmp(&b.2));
    let mut dn: HashMap<String, String> = HashMap::new();
    for (nk, v, _orig) in ordered {
        dn.entry(nk).or_insert(v);
    }
    s.display_names = dn;

    // sessionRecords: canonicalize the stored project path and retain only validated,
    // deterministically ordered records within the hard catalog limit.
    let mut records: Vec<(String, SessionUiRecord)> = s.session_records.drain().collect();
    records.sort_by(|a, b| a.0.cmp(&b.0));
    s.session_records = records
        .into_iter()
        .filter_map(|(key, mut record)| {
            if validate_session_record_key(&key).is_err()
                || validate_session_ui_record(&record).is_err()
            {
                return None;
            }
            record.project_path = normalize_path_str(&record.project_path);
            Some((key, record))
        })
        .take(MAX_SESSION_UI_RECORDS)
        .collect();

    // launchPreferences: normalize project keys; on equivalent-key conflicts keep
    // the value from the lexicographically smallest original key, matching displayNames.
    let mut preferences: Vec<(String, ProjectLaunchPreference, String)> = s
        .launch_preferences
        .drain()
        .map(|(key, value)| (normalize_path_str(&key), value, key))
        .collect();
    preferences.sort_by(|a, b| a.2.cmp(&b.2));
    let mut canonical_preferences = HashMap::new();
    for (normalized, preference, _original) in preferences {
        if canonical_preferences.len() >= MAX_LAUNCH_PREFERENCES {
            break;
        }
        if normalized.is_empty() || validate_project_launch_preference(&preference).is_err() {
            continue;
        }
        canonical_preferences
            .entry(normalized)
            .or_insert(preference);
    }
    s.launch_preferences = canonical_preferences;
}

// ---------- 锁内读改写 helper（排他写 / 共享读）----------

/// 跨进程排他锁内：读最新 → canonicalize → 校验应用 → 原子写 → 返回最新。
/// apply 闭包返回 Result<T>：校验失败返 Err（如别名非法），调用方据此返错，状态不写入。
/// lock_file drop 释放排他锁（RAII；进程崩溃 OS 释放）。
pub(crate) fn with_projects_state_locked<F, T>(
    data_path: &Path,
    lock_path: &Path,
    apply: F,
) -> Result<ProjectsState>
where
    F: FnOnce(&mut ProjectsState) -> Result<T>,
{
    with_projects_state_admitted(
        data_path,
        lock_path,
        &crate::version_history::maintenance::process_admissions(),
        apply,
    )
}

pub(crate) fn with_projects_state_admitted<F, T>(
    data_path: &Path,
    lock_path: &Path,
    gate: &crate::version_history::maintenance::AdmissionGate,
    apply: F,
) -> Result<ProjectsState>
where
    F: FnOnce(&mut ProjectsState) -> Result<T>,
{
    let mut admission = gate
        .begin_mutation()
        .map_err(|e| anyhow::anyhow!(e.code))?
        .preparing();
    let lock_file = open_projects_lock(lock_path)?;

    acquire_lock(&lock_file, /*exclusive*/ true, Duration::from_secs(5))?;

    let result: Result<ProjectsState> = (|| {
        let mut state = get_projects_state_at(data_path)?; // 不存在 -> default
        canonicalize_state(&mut state);
        // This callback can delete CLI history before returning an error. From
        // this point failures are partial/unknown, never inferred to be no-ops.
        let ticket = admission.begin_write();
        apply(&mut state)?;
        write_json_atomic(data_path, &serde_json::to_value(&state)?)?;
        ticket.completed_authoritative_write();
        Ok(state)
    })();
    let _ = lock_file.unlock();
    result
}

/// 永久删除会话(尽力批,非原子):删会话文件 + 清存档标记。
/// 锁内执行;任一文件删除失败或校验失败则整体 Err,projects.json 不变
/// (已删文件不恢复;重试靠「文件不存在视为已删」与「目录消失仍清标记」双路径收敛)。
/// 失败收敛的两种残留状态:①文件已删但标记未清(状态写失败)→ 重试时目录可能已消失,
/// 命中「目录消失仍清标记」收敛;②部分删失败 → 重试时已删文件不存在,跳过后删剩余。
/// 注:目录枚举/文件打开/读取错误经 build_project_path_mapping_strict_at 的 strict 提取传播为 Err,
/// 不折叠成「项目消失」清标记(见 extract_project_path_from_jsonl_strict)。
pub(crate) fn delete_sessions_inner(
    data_path: &Path,
    lock_path: &Path,
    projects_root: &Path,
    project_path: &str,
    session_ids: &[String],
) -> Result<ProjectsState> {
    with_projects_state_locked(data_path, lock_path, move |state| {
        // 0. 空列表:直接成功返回当前 state(不查目录、不动标记)
        if session_ids.is_empty() {
            return Ok(());
        }
        // 1. 校验文件名组件
        for id in session_ids {
            validate_session_id_component(id).map_err(anyhow::Error::msg)?;
        }
        // 2. 全部必须已存档
        let n = normalize_path_str(project_path);
        let archived = state
            .archived_sessions
            .get(&n)
            .ok_or_else(|| anyhow::anyhow!("project has no archived sessions: {n}"))?;
        for id in session_ids {
            if !archived.contains(id) {
                anyhow::bail!("session not archived: {id}");
            }
        }
        // 3. 解析项目目录(多目录 + 等价 key 全集合并)。
        //    扫描失败(root 是文件/权限)→ Err 不动状态(不把 IO 错误折叠成「目录为空」误清标记)。
        //    try_exists 判定 root 真不存在,或查不到项目 → 无处可删,跳过删除直接清标记收敛。
        //    (此时不得 canonicalize root——root 缺失会 canonicalize 失败,违背收敛语义)
        let mapping = build_project_path_mapping_strict_at(projects_root)?;
        let dirs = lookup_project_dirs(&mapping, project_path);
        if !dirs.is_empty() {
            // 4. 可信根边界:canonical 后 prefix 比对,拒 junction/symlink 逃逸。
            //    仅 dirs 非空时计算(有删除目标才需要边界校验)
            let trusted_root = fs::canonicalize(projects_root)
                .map_err(|e| anyhow::anyhow!("canonicalize projects root: {e}"))?;
            // 5. 逐个删除(两扩展名、所有目录);agent- 前缀已被 validate 拒绝,不会命中子代理文件
            for id in session_ids {
                let mut targets = Vec::new();
                for dir in &dirs {
                    for ext in ["jsonl", "txt"] {
                        let p = dir.join(format!("{id}.{ext}"));
                        // try_exists 区分「真不存在」(Ok(false),跳过)与 metadata 错误(Err,传播;
                        // exists() 会把权限错误折叠成 false → 误当已删 → 清标记但文件残留)
                        match p.try_exists() {
                            Ok(true) => targets.push(p),
                            Ok(false) => {}
                            Err(e) => anyhow::bail!("check {} failed: {e}", p.display()),
                        }
                    }
                }
                if targets.is_empty() {
                    continue; // 文件已不存在 -> 容错跳过(幂等)
                }
                for t in &targets {
                    let canon = fs::canonicalize(t)
                        .map_err(|e| anyhow::anyhow!("canonicalize target {}: {e}", t.display()))?;
                    if !canon.starts_with(&trusted_root) {
                        anyhow::bail!("target escapes projects root: {}", t.display());
                    }
                    fs::remove_file(t)
                        .map_err(|e| anyhow::anyhow!("delete {} failed: {e}", t.display()))?;
                }
            }
        }
        // 6. 全部删除成功 -> 清标记
        if let Some(arr) = state.archived_sessions.get_mut(&n) {
            arr.retain(|id| !session_ids.contains(id));
            if arr.is_empty() {
                state.archived_sessions.remove(&n);
            }
        }
        Ok(())
    })
}

// ---------- projects.json command 的锁内 apply（具名化：commands 薄壳与测试直调同一实现）----------

/// 别名校验（与前端 validateDisplayName/input maxlength 同规则）：原始输入 ≤ 32 UTF-16 code unit、无控制字符。
pub(crate) fn validate_display_name_inner(alias: &str) -> Result<()> {
    let len = alias.encode_utf16().count();
    if len > 32 {
        bail!("alias too long ({} > 32)", len);
    }
    if alias.chars().any(|c| c.is_control()) {
        bail!("alias contains control characters");
    }
    Ok(())
}

/// pin_project 的锁内 apply：normalized 幂等置顶
pub(crate) fn apply_pin_project(state: &mut ProjectsState, path: &str) -> Result<()> {
    let n = normalize_path_str(path);
    if !state.pinned_projects.contains(&n) {
        state.pinned_projects.push(n);
    }
    Ok(())
}

/// unpin_project 的锁内 apply：normalized 过滤移除
pub(crate) fn apply_unpin_project(state: &mut ProjectsState, path: &str) -> Result<()> {
    let n = normalize_path_str(path);
    state.pinned_projects.retain(|p| *p != n);
    Ok(())
}

/// archive_session 的锁内 apply：归并到 canonical key 数组，sessionId 去重
pub(crate) fn apply_archive_session(
    state: &mut ProjectsState,
    project_path: &str,
    session_id: &str,
) -> Result<()> {
    let n = normalize_path_str(project_path);
    let arr = state.archived_sessions.entry(n).or_default();
    if !arr.iter().any(|id| id == session_id) {
        arr.push(session_id.to_string());
    }
    Ok(())
}

/// restore_session 的锁内 apply：移除；空数组清理 key；未存档幂等
pub(crate) fn apply_restore_session(
    state: &mut ProjectsState,
    project_path: &str,
    session_id: &str,
) -> Result<()> {
    let n = normalize_path_str(project_path);
    if let Some(arr) = state.archived_sessions.get_mut(&n) {
        arr.retain(|id| id != session_id);
        if arr.is_empty() {
            state.archived_sessions.remove(&n);
        }
    }
    Ok(())
}

/// set_display_name 的锁内 apply：校验失败返 Err（前后端同规则）、删 canonical 等价 key、非空 set / 空 clear
pub(crate) fn apply_set_display_name(
    state: &mut ProjectsState,
    path: &str,
    alias: &str,
) -> Result<()> {
    validate_display_name_inner(alias)?;
    // canonicalize 已合并等价 key，此处 key 已是 normalized，直接覆盖/删除
    let n = normalize_path_str(path);
    let trimmed = alias.trim();
    if trimmed.is_empty() {
        state.display_names.remove(&n);
    } else {
        state.display_names.insert(n, trimmed.to_string());
    }
    Ok(())
}

/// 共享锁内读取完整状态。写者持排他锁时本调用阻塞（有界）直到写完，
/// 不会读到 remove->rename 空窗的「不存在」。
pub(crate) fn read_projects_state_locked(
    data_path: &Path,
    lock_path: &Path,
) -> Result<ProjectsState> {
    read_projects_state_locked_while(data_path, lock_path, &|| false)
}

pub(crate) fn read_projects_state_locked_while(
    data_path: &Path,
    lock_path: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<ProjectsState> {
    if cancelled() {
        bail!("projects state read cancelled");
    }
    let lock_file = open_projects_lock(lock_path)?;
    acquire_lock_with_label_while(
        &lock_file,
        false,
        Duration::from_secs(5),
        "projects.json",
        cancelled,
    )?;
    if cancelled() {
        bail!("projects state read cancelled");
    }
    let state = get_projects_state_at(data_path).map(|mut state| {
        canonicalize_state(&mut state);
        state
    }); // 不存在 -> default；返回前 canonicalize legacy 等价键
    let _ = lock_file.unlock();
    state
}

fn open_projects_lock(path: &Path) -> Result<File> {
    #[cfg(all(test, windows))]
    if let Some(result) = crate::version_history::windows::files::projects_fixture::open_lock(path)
    {
        return Ok(result?);
    }
    ensure_parent(path)?;
    Ok(fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?)
}
