mod checks;
mod cli;
mod codex_observer;
mod codex_observer_reporter;
mod commands;
#[cfg(windows)]
// Existing isolated fixtures source-reuse this module (and its unit tests).
// Production main imports this single library runtime; it does not duplicate it.
#[cfg_attr(test, allow(clippy::duplicate_mod))]
pub mod conpty_runtime;
mod desktop_updater;
mod hook_config;
mod hook_events;
mod hook_server;
mod logger;
#[cfg(all(
    windows,
    any(test, feature = "remote-host", feature = "remote-client-ipc")
))]
mod native_crypto;
#[cfg(feature = "remote-client-ipc")]
mod remote_client_ipc;
#[cfg(feature = "remote-host")]
mod remote_host;
#[cfg(feature = "remote-host")]
mod remote_host_approval;
#[cfg(all(windows, feature = "remote-observer"))]
mod remote_catalogue_snapshot;
#[cfg(all(feature = "remote-host", windows))]
mod remote_host_configuration;
#[cfg(feature = "remote-host")]
mod remote_host_controller;
#[cfg(feature = "remote-host")]
mod remote_host_ipc;
#[cfg(feature = "remote-host")]
mod remote_host_network;
#[cfg(all(feature = "remote-host", windows))]
mod remote_native_pairing_store;
#[cfg(all(feature = "remote-host", windows))]
mod remote_pairing_product;
#[cfg(feature = "remote-host")]
mod remote_unattended;
#[cfg(all(feature = "remote-host", windows))]
mod remote_unattended_store;
pub use codex_observer_reporter::run_entry as run_codex_observer_entry;
mod observer_host;
mod observer_http;
mod observer_registry;
mod paste_trace;
mod platform;
mod pty;
mod pty_decoder;
mod run_lifecycle;
mod run_supervisor;
mod session_index_maintenance;
mod session_name_index;
mod session_ui_record;
mod store;
mod terminal_input;
mod terminal_transport;
#[cfg(test)]
mod tests;
mod updater_http;
mod updater_policy;
mod version_history;

#[cfg(target_os = "macos")]
use tauri::menu::MenuBuilder;
use tauri::Emitter;
use tauri::Manager;

/// 全局缓存环境检查结果（setup 前执行，仅一次）
use std::sync::LazyLock;
use std::sync::Mutex;
static CHECK_RESULTS: LazyLock<Mutex<Vec<checks::CheckResult>>> = LazyLock::new(|| {
    let result = checks::run_checks();
    for failed in result.failed_checks() {
        log::error!("[Check Failed] {}: {}", failed.name, failed.message);
    }
    if result.all_passed() {
        log::info!("Environment checks passed");
    }
    Mutex::new(result.checks)
});

/// Opaque ordinary-startup capability. main obtains it before loading ConPTY;
/// the Tauri application retains the same shared lease for its whole lifetime.
#[cfg(windows)]
pub struct DesktopStartup {
    admission: std::sync::Arc<version_history::windows::startup::OrdinaryStartup>,
}
#[cfg(windows)]
pub fn admit_desktop_startup() -> Result<DesktopStartup, String> {
    version_history::windows::startup::admit_ordinary()
        .map(|admission| DesktopStartup {
            admission: std::sync::Arc::new(admission),
        })
        .map_err(|failure| failure.code)
}
/// Dispatch the independent manager before ordinary startup and diagnostic DLL
/// loading. A UUID selector alone cannot pass its protected child admission.
#[cfg(windows)]
pub fn run_version_manager_entry() -> Result<bool, String> {
    match version_history::manager_entry::observed_request().map_err(|failure| failure.code)? {
        version_history::manager_entry::DesktopEntryRequest::Ordinary => Ok(false),
        version_history::manager_entry::DesktopEntryRequest::ManagerReentry => {
            version_history::manager_runtime::run_reentry(None).map_err(|failure| failure.code)?;
            Ok(true)
        }
        version_history::manager_entry::DesktopEntryRequest::Manager(request) => {
            version_history::manager_runtime::run(request).map_err(|failure| failure.code)?;
            Ok(true)
        }
    }
}

/// 获取缓存的检查结果
pub fn get_check_results() -> Vec<checks::CheckResult> {
    CHECK_RESULTS.lock().unwrap().clone()
}

/// 重新运行检查并更新缓存
pub fn rerun_checks() -> Vec<checks::CheckResult> {
    let result = checks::run_checks();
    for failed in result.failed_checks() {
        log::error!("[Check Failed] {}: {}", failed.name, failed.message);
    }
    if result.all_passed() {
        log::info!("Environment checks passed");
    }
    let mut cache = CHECK_RESULTS.lock().unwrap();
    *cache = result.checks.clone();
    result.checks
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(initial_dir: Option<String>) {
    #[cfg(windows)]
    {
        let startup =
            admit_desktop_startup().expect("ordinary startup requires maintenance admission");
        run_admitted(initial_dir, startup);
    }
    #[cfg(not(windows))]
    run_ordinary(initial_dir);
}

#[cfg(windows)]
pub fn run_admitted(initial_dir: Option<String>, startup: DesktopStartup) {
    run_ordinary(initial_dir, startup)
}

fn run_ordinary(initial_dir: Option<String>, #[cfg(windows)] startup: DesktopStartup) {
    let mut context = tauri::generate_context!();
    let main_config = cli::native_runtime::take_main_config(context.config_mut())
        .expect("main window configuration unavailable");
    let admission = version_history::maintenance::process_admissions();
    let native_runtime = std::sync::Arc::new(
        cli::native_runtime::NativeRuntime::production(admission.clone())
            .expect("native workspace unavailable"),
    );
    let native_setup = native_runtime.clone();
    let native_shutdown = native_runtime.clone();
    let native_exit_shutdown = native_runtime.clone();
    let builder = tauri::Builder::default();
    #[cfg(all(feature = "remote-observer", windows))]
    let builder = builder
        .manage(remote_host_approval::native_observer_enrollment::owner::OwnerService::default());
    #[cfg(feature = "remote-host")]
    let builder = builder.manage(std::sync::Arc::new(
        remote_host::RemoteHostService::default(),
    ));
    #[cfg(feature = "remote-host")]
    let builder = builder.manage(std::sync::Arc::new(
        remote_host_controller::RemoteHostController::default(),
    ));
    #[cfg(feature = "remote-client-ipc")]
    let builder = builder.manage(std::sync::Arc::new(
        remote_client_ipc::RemoteClientService::default(),
    ));
    #[cfg(windows)]
    let builder = builder.manage(startup.admission);
    let app = builder
        .manage(desktop_updater::UpdaterService::default())
        .manage(native_runtime)
        .manage(std::sync::Arc::new(
            version_history::commands::HistoryService::default(),
        ))
        .manage(admission.clone())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .on_window_event(move |window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main"
                    && native_shutdown
                        .binding()
                        .is_ok_and(|binding| binding.blocks_handoff_exit())
                {
                    api.prevent_close();
                    return;
                }
                #[cfg(feature = "remote-host")]
                if window.label() == "main"
                    && remote_host::request_app_exit(
                        window.app_handle(),
                        0,
                        native_shutdown.clone(),
                    )
                {
                    api.prevent_close();
                }
                #[cfg(all(feature = "remote-client-ipc", not(feature = "remote-host")))]
                if window.label() == "main"
                    && remote_client_ipc::request_app_exit(window.app_handle(), 0)
                {
                    api.prevent_close();
                    return;
                }
            }
            #[cfg(not(feature = "remote-host"))]
            if window.label() == "main"
                && matches!(event, tauri::WindowEvent::CloseRequested { .. })
            {
                log::info!("Main window close requested, cleaning up PTYs...");
                native_shutdown.shutdown();
                if let Some(manager) = pty::get_pty_manager() {
                    manager.kill_all();
                }
            }
        })
        .setup(move |app| {
            logger::init();
            // Mint and retain document authority before loading the main page.
            // The original window configuration and legacy PTY behavior remain.
            native_setup.initialize_main(app, &main_config)?;

            // macOS: 注册原生 Copy 菜单项，使 Cmd+C 在 WebView 中生效
            #[cfg(target_os = "macos")]
            {
                let menu = MenuBuilder::new(app).copy().build()?;
                let _ = app.set_menu(menu);
            }

            pty::init_pty_manager(app.handle().clone(), admission.clone());
            log::info!("PTY manager initialized");

            // Windows: 移除原生标题栏（UI 相关，尽早执行）
            #[cfg(target_os = "windows")]
            {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.set_decorations(false);
                }
            }

            // Windows: 禁用 WebView2 浏览器加速键（Ctrl+L/D 等不再被 WebView2 拦截）
            #[cfg(target_os = "windows")]
            {
                if let Some(ww) = app.get_webview_window("main") {
                    let _ = ww.with_webview(|webview| {
                        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
                        use windows_core::Interface;
                        let controller = webview.controller();
                        if let Ok(core_wv) = unsafe { controller.CoreWebView2() } {
                            if let Ok(settings) = unsafe { core_wv.Settings() } {
                                if let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() {
                                    if let Err(e) = unsafe {
                                        settings3.SetAreBrowserAcceleratorKeysEnabled(false)
                                    } {
                                        log::warn!(
                                            "Failed to disable browser accelerator keys: {}",
                                            e
                                        );
                                    } else {
                                        log::info!("WebView2 browser accelerator keys disabled");
                                    }
                                }
                            }
                        }
                    });
                }
            }

            // 异步执行非关键初始化（不阻塞 UI 显示）
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                // Plugin 文件部署（版本匹配时跳过）
                if let Err(e) = hook_config::ensure_plugin_files() {
                    log::warn!(
                        "Failed to create plugin files: {}. Hook monitoring may not work.",
                        e
                    );
                }
                // Hook HTTP 服务器
                hook_server::init(handle.clone()).await;

                // 如果通过命令行参数传入了目录（右键菜单打开），延迟 emit 事件给前端
                if let Some(dir) = initial_dir {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    let _ = handle.emit("open-directory", dir);
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            #[cfg(feature = "remote-client-ipc")]
            remote_client_ipc::remote_client_current,
            commands::remote_pairing_list,
            commands::remote_pairing_select,
            commands::remote_pairing_forget,
            commands::remote_pairing_forget_cancel,
            commands::remote_registration_request,
            commands::remote_registration_current,
            commands::remote_registration_cancel,
            commands::remote_host_current,
            commands::remote_short_request,
            commands::remote_reconnect_request,
            commands::remote_short_advance,
            commands::remote_short_current,
            commands::remote_short_close,
            commands::remote_host_pairing_scope,
            #[cfg(all(feature = "remote-observer", windows))]
            remote_host_approval::native_observer_enrollment::ipc::remote_native_observer_setup,
            commands::remote_host_request,
            commands::remote_host_cancel,
            commands::remote_host_start,
            commands::remote_host_configure,
            commands::remote_host_discard_candidate,
            #[cfg(feature = "remote-client-ipc")]
            remote_client_ipc::remote_client_snapshot,
            #[cfg(feature = "remote-client-ipc")]
            remote_client_ipc::remote_client_exchange,
            #[cfg(feature = "remote-client-ipc")]
            remote_client_ipc::remote_client_close,
            desktop_updater::get_updater_settings,
            desktop_updater::save_updater_settings,
            desktop_updater::save_updater_channel,
            desktop_updater::test_updater_proxy,
            desktop_updater::check_desktop_update,
            desktop_updater::install_desktop_update,
            desktop_updater::cancel_desktop_update,
            version_history::commands::list_history,
            version_history::commands::select_history,
            version_history::commands::begin_prepare_history,
            version_history::commands::prepare_history,
            version_history::commands::cancel_prepare_history,
            version_history::commands::begin_switch,
            version_history::commands::inspect_switch,
            version_history::commands::inspect_historical_install,
            version_history::commands::begin_historical_install,
            commands::native_get_scope,
            commands::native_probe_cli_version,
            commands::native_cancel_cli_version_probe,
            commands::native_list_resources,
            commands::native_unarchive_session,
            commands::legacy_claude_root_key,
            cli::commands::cli_start,
            cli::commands::cli_prepare_opencode_session,
            cli::commands::cli_get_launch_status,
            cli::commands::cli_get_observer_status,
            cli::commands::cli_diagnostic_capture,
            cli::commands::cli_rename_session,
            cli::commands::cli_archive_session,
            cli::commands::cli_recycle_session,
            cli::commands::cli_set_opencode_archive,
            cli::commands::cli_preview_session_delete,
            cli::commands::cli_confirm_session_delete,
            cli::commands::cli_inspect_session_delete,
            cli::commands::cli_session_index_maintenance,
            cli::commands::cli_cancel_launch,
            cli::commands::cli_ack_output,
            cli::commands::cli_input_begin,
            cli::commands::cli_input_chunk,
            cli::commands::cli_input_commit,
            cli::commands::cli_input_abort,
            cli::commands::cli_input_protocol,
            cli::commands::cli_resize,
            cli::commands::cli_stop,
            cli::commands::cli_list_profiles,
            cli::commands::cli_patch_profile,
            cli::commands::cli_get_availability,
            cli::commands::cli_discover_programs,
            cli::project_commands::cli_list_projects,
            cli::project_commands::cli_register_project,
            cli::project_commands::cli_patch_project,
            cli::project_commands::cli_remove_project,
            commands::get_home_data,
            commands::get_check_results,
            commands::run_checks,
            commands::pty_spawn,
            paste_trace::pty_input,
            commands::pty_resize,
            commands::pty_kill,
            commands::pty_kill_all,
            commands::get_projects,
            commands::get_project_info,
            commands::get_sessions,
            commands::get_session_count,
            commands::get_all_recent_sessions,
            commands::get_session_details,
            commands::search_session_messages,
            commands::get_app_config,
            commands::update_app_config,
            commands::get_projects_state,
            commands::pin_project,
            commands::unpin_project,
            commands::archive_session,
            commands::restore_session,
            commands::set_display_name,
            commands::upsert_session_ui_record,
            commands::remove_session_ui_record,
            commands::set_project_launch_preference,
            commands::delete_sessions,
            commands::get_default_claude_options,
            commands::save_default_claude_options,
            commands::save_last_project,
            commands::open_in_file_manager,
            commands::get_project_config,
            commands::get_all_agents,
            commands::get_all_skills,
            commands::get_all_mcp_servers,
            commands::get_all_plugins,
            commands::test_communication,
            commands::get_app_path,
            commands::spawn_new_instance,
            commands::log_message,
        ])
        .build(context)
        .expect("error while building tauri application");
    app.run(move |_app_handle, event| {
        if let tauri::RunEvent::ExitRequested {
            ref api,
            code: _code,
            ..
        } = event
        {
            if native_exit_shutdown
                .binding()
                .is_ok_and(|binding| binding.blocks_handoff_exit())
            {
                api.prevent_exit();
                return;
            }
            #[cfg(feature = "remote-host")]
            if remote_host::request_app_exit(
                _app_handle,
                _code.unwrap_or(0),
                native_exit_shutdown.clone(),
            ) {
                api.prevent_exit();
                return;
            }
            #[cfg(all(feature = "remote-client-ipc", not(feature = "remote-host")))]
            {
                if remote_client_ipc::request_app_exit(_app_handle, _code.unwrap_or(0)) {
                    api.prevent_exit();
                    return;
                }
            }
        }
        if matches!(
            event,
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
        ) {
            #[cfg(not(feature = "remote-host"))]
            native_exit_shutdown.shutdown();
            // 补齐不经窗口 CloseRequested 的退出路径（如更新安装后的退出）。
            // kill_all 先 drain 再逐个杀，窗口关闭路径已清理过时此处为空操作。
            if let Some(manager) = pty::get_pty_manager() {
                manager.kill_all();
            }
        }
    });
}
