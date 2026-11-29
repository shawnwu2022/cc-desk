//! Tauri Commands 模块
//! 定义所有 IPC 命令

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::checks::CheckResult;
use crate::pty::get_pty_manager;
use crate::store::{
    apply_archive_session, apply_pin_project, apply_restore_session, apply_set_display_name,
    apply_unpin_project, AgentInfo, AppConfig, HomeData, McpServerInfo, PluginInfo, Project,
    ProjectConfig, ProjectLaunchPreference, ProjectsState, SessionDetails, SessionInfo,
    SessionSearchResult, SessionUiRecord, SkillInfo,
};
// 别名校验已下沉 store（apply_set_display_name 内部使用）；测试仍从原路径导入，故 test 构建下保留
#[cfg(test)]
pub(crate) use crate::store::validate_display_name_inner;

// ==================== PTY Commands ====================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtySpawnOptions {
    id: String,
    cwd: String,
    #[serde(rename = "type")]
    pty_type: String, // "claude" | "shell"
    cols: Option<u16>,
    rows: Option<u16>,
    resume_session_id: Option<String>,
    args: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PtySpawnResult {
    id: String,
    #[serde(rename = "type")]
    pty_type: String,
    cwd: String,
    /// 本次启动冻结的根身份证明；前端据此决定该终端能否作为默认根历史的同源孪生。
    uses_default_claude_root: bool,
}

/// 启动 PTY。ID 由前端预分配，使事件路由在子进程启动前就绪。
#[tauri::command]
pub async fn pty_spawn(
    options: PtySpawnOptions,
    _app_handle: AppHandle,
) -> Result<Option<PtySpawnResult>, String> {
    let PtySpawnOptions {
        id,
        cwd,
        pty_type,
        cols,
        rows,
        resume_session_id,
        args,
    } = options;
    let cols = cols.unwrap_or(80);
    let rows = rows.unwrap_or(24);

    let manager = get_pty_manager().ok_or_else(|| "PTY manager not initialized".to_string())?;
    let result = if pty_type == "shell" {
        manager.spawn_shell(id, &cwd, cols, rows)
    } else {
        manager.spawn_claude(id, &cwd, cols, rows, resume_session_id, args)
    };

    result
        .map(|info| {
            Some(PtySpawnResult {
                id: info.id,
                pty_type: info.pty_type,
                cwd: info.cwd,
                uses_default_claude_root: info.uses_default_claude_root,
            })
        })
        .map_err(|error| error.to_string())
}

/// 写入 PTY 输入；IPC 入口由 paste_trace 包装器注册，避免重复导出命令宏。
pub async fn pty_input(id: String, data: String, source: Option<String>) -> Result<bool, String> {
    let manager = get_pty_manager().ok_or_else(|| "PTY manager not initialized".to_string())?;

    manager
        .write(&id, &data, source.as_deref())
        .map(|_| true)
        .map_err(|e| e.to_string())
}

/// resize PTY
#[tauri::command]
pub async fn pty_resize(id: String, cols: u16, rows: u16) -> Result<bool, String> {
    let manager = get_pty_manager().ok_or_else(|| "PTY manager not initialized".to_string())?;

    manager
        .resize(&id, cols, rows)
        .map(|_| true)
        .map_err(|e| e.to_string())
}

/// 杀掉 PTY
#[tauri::command]
pub async fn pty_kill(id: String) -> Result<bool, String> {
    let manager = get_pty_manager().ok_or_else(|| "PTY manager not initialized".to_string())?;

    tauri::async_runtime::spawn_blocking(move || manager.kill(&id))
        .await
        .map_err(|_| "PTY stop worker unavailable".to_string())?
        .map(|_| true)
        .map_err(|e| e.to_string())
}

/// 杀掉所有 PTY
#[tauri::command]
pub async fn pty_kill_all() -> Result<(), String> {
    let manager = get_pty_manager().ok_or_else(|| "PTY manager not initialized".to_string())?;

    manager.kill_all();
    Ok(())
}

// ==================== Store Commands ====================

pub(crate) async fn spawn_blocking_store<F, R>(command: &'static str, f: F) -> Result<R, String>
where
    F: FnOnce() -> anyhow::Result<R> + Send + 'static,
    R: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|error| format!("{command} blocking task failed: {error}"))?
        .map_err(|error| error.to_string())
}

pub(crate) async fn dispatch_indexed_store<F, R, G>(
    command: &'static str,
    load: F,
    flush: G,
) -> Result<R, String>
where
    F: FnOnce() -> anyhow::Result<crate::session_name_index::IndexedResult<R>> + Send + 'static,
    R: Send + 'static,
    G: FnOnce(crate::session_name_index::PendingIndexFlush) -> anyhow::Result<()> + Send + 'static,
{
    let indexed = spawn_blocking_store(command, load).await?;
    if let Some(pending_flush) = indexed.pending_flush {
        if pending_flush
            .route
            .as_ref()
            .is_some_and(|route| crate::session_index_maintenance::production().is_staging(route))
        {
            // 维护扫描必须确认暂存写回后才报告该来源成功；普通读取仍保持 detached。
            let route = pending_flush.route.clone();
            let result = tokio::task::spawn_blocking(move || flush(pending_flush)).await;
            if !matches!(result, Ok(Ok(()))) {
                if let Some(route) = route.as_ref() {
                    crate::session_index_maintenance::production().record_failure(route);
                }
                return Err("MAINTENANCE_UNAVAILABLE".into());
            }
            return Ok(indexed.value);
        }
        let _flush_task = tokio::task::spawn_blocking(move || {
            let _ = flush(pending_flush);
        });
    }
    Ok(indexed.value)
}

fn flush_session_name_index(
    pending: crate::session_name_index::PendingIndexFlush,
) -> anyhow::Result<()> {
    let store = crate::session_name_index::SessionNameIndexStore::production()?;
    store.flush_pending(pending)?;
    Ok(())
}

/// 获取环境检查结果
#[tauri::command]
pub async fn get_check_results() -> Result<Vec<CheckResult>, String> {
    Ok(crate::get_check_results())
}

/// 重新运行环境检查
#[tauri::command]
pub async fn run_checks() -> Result<Vec<CheckResult>, String> {
    Ok(crate::rerun_checks())
}

/// 一次获取首页数据（项目列表 + 近期会话 + 启动摘要），合并原 get_project_startup_state，
/// 避免启动时重复全扫 ~/.claude/projects/。
#[tauri::command]
pub async fn get_home_data(
    project_limit: Option<usize>,
    session_limit: Option<usize>,
    last_opened: String,
    hidden: Vec<String>,
) -> Result<HomeData, String> {
    let project_limit = project_limit.unwrap_or(12);
    let session_limit = session_limit.unwrap_or(20);
    dispatch_indexed_store(
        "get_home_data",
        move || {
            crate::store::get_home_data_indexed(project_limit, session_limit, &last_opened, &hidden)
        },
        flush_session_name_index,
    )
    .await
}

/// 获取项目列表（支持分页）
#[tauri::command]
pub async fn get_projects(
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<Project>, String> {
    spawn_blocking_store("get_projects", move || {
        crate::store::get_projects(limit, offset)
    })
    .await
}

/// 获取项目信息
#[tauri::command]
pub async fn get_project_info(path: String) -> Result<Option<Project>, String> {
    spawn_blocking_store("get_project_info", move || {
        crate::store::get_project_info(&path)
    })
    .await
}

/// 获取会话列表
#[tauri::command]
pub async fn get_sessions(
    project_path: String,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<SessionInfo>, String> {
    let limit = limit.unwrap_or(20);
    let offset = offset.unwrap_or(0);
    dispatch_indexed_store(
        "get_sessions",
        move || crate::store::get_sessions_indexed(&project_path, limit, offset),
        flush_session_name_index,
    )
    .await
}

/// 获取会话总数
#[tauri::command]
pub async fn get_session_count(project_path: String) -> Result<usize, String> {
    spawn_blocking_store("get_session_count", move || {
        crate::store::get_session_count(&project_path)
    })
    .await
}

/// 获取所有项目的近期会话
#[tauri::command]
pub async fn get_all_recent_sessions(limit: Option<usize>) -> Result<Vec<SessionInfo>, String> {
    let limit = limit.unwrap_or(20);
    dispatch_indexed_store(
        "get_all_recent_sessions",
        move || crate::store::get_all_recent_sessions_indexed(limit),
        flush_session_name_index,
    )
    .await
}

/// 获取会话详情
#[tauri::command]
pub async fn get_session_details(
    project_path: String,
    session_id: String,
) -> Result<Option<SessionDetails>, String> {
    spawn_blocking_store("get_session_details", move || {
        crate::store::get_session_details(&project_path, &session_id)
    })
    .await
}

/// 搜索会话消息内容
#[tauri::command]
pub async fn search_session_messages(
    project_path: String,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SessionSearchResult>, String> {
    let limit = limit.unwrap_or(20);
    spawn_blocking_store("search_session_messages", move || {
        crate::store::search_session_messages(&project_path, &query, limit)
    })
    .await
}

/// 获取应用配置
#[tauri::command]
pub async fn get_app_config() -> Result<AppConfig, String> {
    spawn_blocking_store("get_app_config", crate::store::get_app_config).await
}

/// 更新应用配置
#[tauri::command]
pub async fn update_app_config(updates: serde_json::Value) -> Result<(), String> {
    crate::store::update_app_config(updates).map_err(|e| e.to_string())
}

/// 在 spawn_blocking 内执行 projects.json 锁操作（共享 data_and_lock_paths 路径解析），
/// 统一 JoinError + anyhow::Error → String 转换，避免读/写路径重复 envelope。
async fn spawn_blocking_locked<F, R>(f: F) -> Result<R, String>
where
    F: FnOnce(&std::path::Path, &std::path::Path) -> anyhow::Result<R> + Send + 'static,
    R: Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let (d, l) = crate::store::data_and_lock_paths()?;
        f(&d, &l)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// 获取 projects 状态（共享锁读，与写入事务互斥并返回 canonical 状态）
#[tauri::command]
pub async fn get_projects_state() -> Result<ProjectsState, String> {
    spawn_blocking_locked(crate::store::read_projects_state_locked).await
}

async fn apply_projects_state_blocking<F>(apply: F) -> Result<ProjectsState, String>
where
    F: FnOnce(&mut ProjectsState) -> anyhow::Result<()> + Send + 'static,
{
    spawn_blocking_locked(move |d, l| crate::store::with_projects_state_locked(d, l, apply)).await
}

/// 置顶项目（锁内幂等：已含 normalized 等价则不重复）
#[tauri::command]
pub async fn pin_project(path: String) -> Result<ProjectsState, String> {
    apply_projects_state_blocking(move |s| apply_pin_project(s, &path)).await
}

/// 取消置顶（锁内 normalized 过滤移除）
#[tauri::command]
pub async fn unpin_project(path: String) -> Result<ProjectsState, String> {
    apply_projects_state_blocking(move |s| apply_unpin_project(s, &path)).await
}

/// 存档会话（锁内归并到 canonical key 数组，sessionId 去重）
#[tauri::command]
pub async fn archive_session(
    project_path: String,
    session_id: String,
) -> Result<ProjectsState, String> {
    spawn_blocking_locked(move |d, l| {
        #[cfg(all(windows, feature = "remote-observer"))]
        let _catalogue_mutation =
            crate::remote_catalogue_snapshot::production_fence().begin_mutation();
        crate::store::with_projects_state_locked(d, l, move |s| {
            apply_archive_session(s, &project_path, &session_id)
        })
    })
    .await
}

/// 恢复会话（锁内从数组移除，空数组清理 key；未存档幂等）
#[tauri::command]
pub async fn restore_session(
    project_path: String,
    session_id: String,
) -> Result<ProjectsState, String> {
    spawn_blocking_locked(move |d, l| {
        #[cfg(all(windows, feature = "remote-observer"))]
        let _catalogue_mutation =
            crate::remote_catalogue_snapshot::production_fence().begin_mutation();
        crate::store::with_projects_state_locked(d, l, move |s| {
            apply_restore_session(s, &project_path, &session_id)
        })
    })
    .await
}

/// 设别名（锁内校验 + 删 canonical 等价 key + 非空 set / 空 clear）
#[tauri::command]
pub async fn set_display_name(path: String, alias: String) -> Result<ProjectsState, String> {
    apply_projects_state_blocking(move |s| apply_set_display_name(s, &path, &alias)).await
}

/// Upsert one bounded user-interface session record without replacing unrelated state.
#[tauri::command]
pub async fn upsert_session_ui_record(
    record_key: String,
    record: SessionUiRecord,
    open_only: Option<bool>,
) -> Result<ProjectsState, String> {
    apply_projects_state_blocking(move |s| {
        crate::store::validate_session_record_key(&record_key)?;
        crate::store::validate_session_ui_record(&record)?;
        if !s.session_records.contains_key(&record_key)
            && s.session_records.len() >= crate::store::MAX_SESSION_UI_RECORDS
        {
            bail!("session record capacity reached");
        }
        let mut canonical = record;
        canonical.project_path = crate::store::normalize_path_str(&canonical.project_path);
        canonical = crate::session_ui_record::merge_record(
            s.session_records.get(&record_key),
            canonical,
            open_only.unwrap_or(false),
        );
        s.session_records.insert(record_key, canonical);
        Ok::<(), anyhow::Error>(())
    })
    .await
}

/// Remove one user-interface session record; missing keys are idempotent success.
#[tauri::command]
pub async fn remove_session_ui_record(record_key: String) -> Result<ProjectsState, String> {
    apply_projects_state_blocking(move |s| {
        crate::store::validate_session_record_key(&record_key)?;
        s.session_records.remove(&record_key);
        Ok::<(), anyhow::Error>(())
    })
    .await
}

/// Store the last successful per-project CLI/config selection without exposing profiles in the shell.
#[tauri::command]
pub async fn set_project_launch_preference(
    project_path: String,
    preference: ProjectLaunchPreference,
) -> Result<ProjectsState, String> {
    apply_projects_state_blocking(move |s| {
        crate::store::validate_project_path_identity(&project_path)?;
        crate::store::validate_project_launch_preference(&preference)?;
        let key = crate::store::normalize_path_str(&project_path);
        if !s.launch_preferences.contains_key(&key)
            && s.launch_preferences.len() >= crate::store::MAX_LAUNCH_PREFERENCES
        {
            bail!("launch preference capacity reached");
        }
        s.launch_preferences.insert(key, preference);
        Ok::<(), anyhow::Error>(())
    })
    .await
}

/// 永久删除已存档会话(尽力批,非原子):删文件 + 清标记。薄壳,核心在 store::delete_sessions_inner。
#[tauri::command]
pub async fn delete_sessions(
    project_path: String,
    session_ids: Vec<String>,
) -> Result<ProjectsState, String> {
    tokio::task::spawn_blocking(move || {
        #[cfg(all(windows, feature = "remote-observer"))]
        let _catalogue_mutation =
            crate::remote_catalogue_snapshot::production_fence().begin_mutation();
        let (data, lock) = crate::store::data_and_lock_paths()?;
        let root = crate::store::claude_projects_root()?;
        crate::store::delete_sessions_inner(&data, &lock, &root, &project_path, &session_ids)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// 获取默认 Claude 选项
#[tauri::command]
pub async fn get_default_claude_options() -> Result<crate::store::DefaultClaudeOptions, String> {
    crate::store::get_default_claude_options().map_err(|e| e.to_string())
}

/// 保存默认 Claude 选项
#[tauri::command]
pub async fn save_default_claude_options(
    options: crate::store::DefaultClaudeOptions,
) -> Result<(), String> {
    crate::store::save_default_claude_options(options).map_err(|e| e.to_string())
}

/// 保存最近打开项目
#[tauri::command]
pub async fn save_last_project(path: String) -> Result<(), String> {
    crate::store::save_last_project(&path).map_err(|e| e.to_string())
}

/// 在文件管理器中打开
#[tauri::command]
pub async fn open_in_file_manager(path: String) -> Result<(), String> {
    crate::platform::open_in_file_manager(&path)
}

/// 测试命令（验证通信）
#[tauri::command]
pub async fn test_communication(message: String) -> Result<String, String> {
    Ok(format!("Received: {}", message))
}

/// 获取项目配置
#[tauri::command]
pub async fn get_project_config(project_path: String) -> Result<ProjectConfig, String> {
    spawn_blocking_store("get_project_config", move || {
        crate::store::get_project_config(&project_path)
    })
    .await
}

/// 获取所有 Agents（包括 built-in、plugin、user、project）
#[tauri::command]
pub async fn get_all_agents(project_path: String) -> Result<Vec<AgentInfo>, String> {
    spawn_blocking_store("get_all_agents", move || {
        crate::store::get_all_agents(&project_path)
    })
    .await
}

/// 获取所有 Skills（包括 project、user、plugin）
#[tauri::command]
pub async fn get_all_skills(project_path: String) -> Result<Vec<SkillInfo>, String> {
    spawn_blocking_store("get_all_skills", move || {
        crate::store::get_all_skills(&project_path)
    })
    .await
}

/// 获取所有 MCP Servers（包括 plugin 和配置的）
#[tauri::command]
pub async fn get_all_mcp_servers(project_path: String) -> Result<Vec<McpServerInfo>, String> {
    spawn_blocking_store("get_all_mcp_servers", move || {
        crate::store::get_all_mcp_servers(&project_path)
    })
    .await
}

/// 获取所有 Plugins（使用 --json）
#[tauri::command]
pub async fn get_all_plugins(project_path: String) -> Result<Vec<PluginInfo>, String> {
    spawn_blocking_store("get_all_plugins", move || {
        crate::store::get_all_plugins(&project_path)
    })
    .await
}

// ==================== Logging Commands ====================

/// 前端日志写入
#[tauri::command]
pub async fn log_message(webview: tauri::WebviewWindow, level: String, message: String) {
    crate::logger::log_frontend_message(webview.label(), &level, &message);
}

/// 获取当前应用可执行文件路径（用于启动新实例）
#[tauri::command]
pub fn get_app_path() -> String {
    std::env::current_exe()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}

/// 启动新的应用实例
#[tauri::command]
pub fn spawn_new_instance() -> Result<(), String> {
    let app_path = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = crate::platform::new_command(&app_path.to_string_lossy());
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

// ==================== Authenticated native observations (D12) ====================
#[tauri::command]
pub(crate) async fn native_get_scope(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
) -> std::result::Result<
    crate::cli::native_projection::wire::SourceRef,
    crate::cli::native_projection::diagnostics::ProjectionFailure,
> {
    runtime.projection_scope(&webview, &request).await
}
#[tauri::command]
pub(crate) async fn native_list_resources(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
) -> std::result::Result<
    crate::cli::native_projection::wire::ProjectionResult,
    crate::cli::native_projection::diagnostics::ProjectionFailure,
> {
    runtime.projection_read(&webview, &request).await
}

/// legacy Claude 折叠证明：固定历史根 `~/.claude` 的 native 目录身份 key
/// （与 SourceRef.sourceRootKey 同源同格式）。调用方每次使用前重查目录身份，
/// 替换或验证失败时撤销旧 lease。终端环境/shell 证明另随每次 PTY 启动冻结，
/// 不用当前配置重判已启动终端。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyClaudeRootProof {
    pub root_key: String,
}

#[tauri::command]
pub async fn legacy_claude_root_key() -> Result<LegacyClaudeRootProof, String> {
    let dir = crate::store::get_claude_dir().map_err(|e| e.to_string())?;
    let root_key = crate::cli::native_projection::scoped_fs::Root::open(&dir)
        .map(|root| root.key().to_owned())
        .map_err(|e| e.to_string())?;
    Ok(LegacyClaudeRootProof { root_key })
}

/// 恢复 CLI 自身归档的会话（当前仅 codex 有该子命令）。归档状态归 CLI 所有，
/// 这里只请求 CLI 执行 `unarchive`，Desk 不触碰 CLI 的归档文件。
#[tauri::command]
pub(crate) async fn native_unarchive_session(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
) -> std::result::Result<(), crate::cli::types::SafeError> {
    runtime.unarchive(&webview, &request).await
}

#[tauri::command]
pub(crate) async fn native_probe_cli_version(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
) -> Result<
    crate::cli::launch_service::diagnostic_versions::ProbeResult,
    crate::cli::types::SafeError,
> {
    runtime.probe_cli_version(&webview, &request).await
}
#[tauri::command]
pub(crate) fn native_cancel_cli_version_probe(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
) -> Result<
    crate::cli::launch_service::diagnostic_versions::CancelResult,
    crate::cli::types::SafeError,
> {
    runtime.cancel_cli_version(&webview, &request)
}

#[cfg(feature = "remote-host")]
#[tauri::command]
pub(crate) fn remote_host_current(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    controller: tauri::State<
        '_,
        std::sync::Arc<crate::remote_host_controller::RemoteHostController>,
    >,
) -> Result<crate::remote_host_controller::HostControlReply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_host_current(webview, request, runtime, controller)
}

#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_host_pairing_scope(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
) -> Result<crate::remote_host_ipc::HostPairingScope, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_host_pairing_scope(webview, request, runtime)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_host_pairing_scope() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
#[cfg(not(feature = "remote-host"))]
#[tauri::command]
pub(crate) fn remote_host_current() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}

#[cfg(feature = "remote-host")]
#[tauri::command]
pub(crate) fn remote_host_request(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    controller: tauri::State<
        '_,
        std::sync::Arc<crate::remote_host_controller::RemoteHostController>,
    >,
) -> Result<crate::remote_host_controller::HostControlReply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_host_request(webview, request, runtime, controller)
}
#[cfg(not(feature = "remote-host"))]
#[tauri::command]
pub(crate) fn remote_host_request() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}

#[cfg(feature = "remote-host")]
#[tauri::command]
pub(crate) fn remote_host_cancel(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    controller: tauri::State<
        '_,
        std::sync::Arc<crate::remote_host_controller::RemoteHostController>,
    >,
) -> Result<crate::remote_host_controller::HostControlReply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_host_cancel(webview, request, runtime, controller)
}
#[cfg(not(feature = "remote-host"))]
#[tauri::command]
pub(crate) fn remote_host_cancel() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}

#[cfg(all(test, not(feature = "remote-host")))]
#[test]
#[allow(non_snake_case)]
fn RemoteHost_UnsupportedCurrent_001() {
    assert_eq!(
        remote_host_current().unwrap_err().code,
        "REMOTE_HOST_UNAVAILABLE"
    );
}
#[cfg(all(test, not(feature = "remote-host")))]
#[test]
#[allow(non_snake_case)]
fn RemoteHost_UnsupportedRequest_002() {
    assert_eq!(
        remote_host_request().unwrap_err().code,
        "REMOTE_HOST_UNAVAILABLE"
    );
}
#[cfg(all(test, not(feature = "remote-host")))]
#[test]
#[allow(non_snake_case)]
fn RemoteHost_UnsupportedCancel_003() {
    assert_eq!(
        remote_host_cancel().unwrap_err().code,
        "REMOTE_HOST_UNAVAILABLE"
    );
}

#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_host_start(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    controller: tauri::State<
        '_,
        std::sync::Arc<crate::remote_host_controller::RemoteHostController>,
    >,
    service: tauri::State<'_, std::sync::Arc<crate::remote_host::RemoteHostService>>,
) -> Result<crate::remote_host_controller::HostControlReply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_host_start(webview, request, runtime, controller, service)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_host_start() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
#[cfg(all(test, not(all(feature = "remote-host", windows))))]
#[test]
#[allow(non_snake_case)]
fn RemoteHostDisabled_StartRejectsBeforeDecode_004() {
    assert_eq!(
        remote_host_start().unwrap_err().code,
        "REMOTE_HOST_UNAVAILABLE"
    );
}

#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_host_configure(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    controller: tauri::State<
        '_,
        std::sync::Arc<crate::remote_host_controller::RemoteHostController>,
    >,
) -> Result<crate::remote_host_configuration::ConfigurationReply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_host_configure(webview, request, runtime, controller)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_host_configure() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_host_discard_candidate(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    controller: tauri::State<
        '_,
        std::sync::Arc<crate::remote_host_controller::RemoteHostController>,
    >,
) -> Result<(), crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_host_discard_candidate(webview, request, runtime, controller)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_host_discard_candidate() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
#[cfg(all(test, not(all(feature = "remote-host", windows))))]
#[test]
#[allow(non_snake_case)]
fn RemoteHostDisabled_CandidateRejectsBeforeDecode_005() {
    assert_eq!(
        remote_host_configure().unwrap_err().code,
        "REMOTE_HOST_UNAVAILABLE"
    );
    assert_eq!(
        remote_host_discard_candidate().unwrap_err().code,
        "REMOTE_HOST_UNAVAILABLE"
    );
}
#[cfg(all(test, not(all(feature = "remote-host", windows))))]
#[test]
#[allow(non_snake_case)]
fn HostPairingScope_DisabledRejects_003() {
    assert_eq!(
        remote_host_pairing_scope().unwrap_err().code,
        "REMOTE_HOST_UNAVAILABLE"
    );
}
#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) async fn remote_registration_request(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    controller: tauri::State<
        '_,
        std::sync::Arc<crate::remote_host_controller::RemoteHostController>,
    >,
    service: tauri::State<'_, std::sync::Arc<crate::remote_host::RemoteHostService>>,
) -> Result<crate::remote_host_controller::startup::RegistrationReply, crate::cli::types::SafeError>
{
    crate::remote_host_ipc::remote_registration_request(
        webview, request, runtime, controller, service,
    )
    .await
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_registration_request() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) async fn remote_registration_current(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    service: tauri::State<'_, std::sync::Arc<crate::remote_host::RemoteHostService>>,
) -> Result<crate::remote_host_controller::startup::RegistrationReply, crate::cli::types::SafeError>
{
    crate::remote_host_ipc::remote_registration_current(webview, request, runtime, service, false)
        .await
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) async fn remote_registration_current() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) async fn remote_registration_cancel(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    service: tauri::State<'_, std::sync::Arc<crate::remote_host::RemoteHostService>>,
) -> Result<crate::remote_host_controller::startup::RegistrationReply, crate::cli::types::SafeError>
{
    crate::remote_host_ipc::remote_registration_current(webview, request, runtime, service, true)
        .await
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) async fn remote_registration_cancel() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}

#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_pairing_list(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
) -> Result<crate::remote_pairing_product::PairingList, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_pairing_list(webview, request, runtime)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_pairing_list() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_pairing_select(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    controller: tauri::State<
        '_,
        std::sync::Arc<crate::remote_host_controller::RemoteHostController>,
    >,
) -> Result<crate::remote_host_configuration::ConfigurationReply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_pairing_select(webview, request, runtime, controller)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_pairing_select() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) async fn remote_pairing_forget(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
) -> Result<crate::remote_pairing_product::ForgetReply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_pairing_forget(webview, request, runtime).await
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) async fn remote_pairing_forget() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_pairing_forget_cancel(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
) -> Result<(), crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_pairing_forget_cancel(webview, request, runtime)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_pairing_forget_cancel() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}

#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_short_request(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    service: tauri::State<'_, std::sync::Arc<crate::remote_host::RemoteHostService>>,
) -> Result<crate::remote_host::short_session::Reply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_short_request(webview, request, runtime, service)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_short_request() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}

#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_reconnect_request(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    service: tauri::State<'_, std::sync::Arc<crate::remote_host::RemoteHostService>>,
) -> Result<crate::remote_host::short_session::Reply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_reconnect_request(webview, request, runtime, service)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_reconnect_request() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}

#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_short_advance(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    service: tauri::State<'_, std::sync::Arc<crate::remote_host::RemoteHostService>>,
) -> Result<crate::remote_host::short_session::Reply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_short_advance(webview, request, runtime, service)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_short_advance() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}

#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_short_current(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    service: tauri::State<'_, std::sync::Arc<crate::remote_host::RemoteHostService>>,
) -> Result<crate::remote_host::short_session::Reply, crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_short_current(webview, request, runtime, service)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_short_current() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}

#[cfg(all(feature = "remote-host", windows))]
#[tauri::command]
pub(crate) fn remote_short_close(
    webview: tauri::Webview,
    request: tauri::ipc::Request<'_>,
    runtime: tauri::State<'_, std::sync::Arc<crate::cli::native_runtime::NativeRuntime>>,
    service: tauri::State<'_, std::sync::Arc<crate::remote_host::RemoteHostService>>,
) -> Result<(), crate::cli::types::SafeError> {
    crate::remote_host_ipc::remote_short_close(webview, request, runtime, service)
}
#[cfg(not(all(feature = "remote-host", windows)))]
#[tauri::command]
pub(crate) fn remote_short_close() -> Result<(), crate::cli::types::SafeError> {
    Err(crate::cli::profiles::error("REMOTE_HOST_UNAVAILABLE"))
}
