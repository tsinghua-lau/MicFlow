// MicFlow - 库入口
// Tauri Builder 配置、插件注册、命令注册、服务初始化

mod commands;
mod services;
mod state;
mod utils;
mod windows;

use commands::settings::TrayState;
use services::push_to_talk::PushToTalkOrchestrator;
use state::AppState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::tray::TrayIconBuilder;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::{Emitter, Listener, Manager, WindowEvent};
use tokio::sync::Mutex;

/// 全局 PushToTalk 编排器
pub type OrchestratorState = Arc<Mutex<Option<PushToTalkOrchestrator>>>;

/// 全局标记：设置窗口是否可见（线程安全，避免跨线程调用 AppKit API）
pub static SETTINGS_WINDOW_VISIBLE: AtomicBool = AtomicBool::new(false);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // ===== 插件注册 =====
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Debug)
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        // ===== 全局状态注册 =====
        .manage(AppState::new())
        .manage(Arc::new(Mutex::new(None::<PushToTalkOrchestrator>)) as OrchestratorState)
        .manage(Arc::new(TrayState::new()))
        // ===== 命令注册 =====
        .invoke_handler(tauri::generate_handler![
            commands::asr::start_asr,
            commands::asr::stop_asr,
            commands::asr::send_audio,
            commands::asr::get_asr_status,
            commands::asr::get_asr_config,
            commands::asr::set_asr_config,
            commands::asr::test_asr_connection,
            commands::permissions::check_permissions,
            commands::permissions::request_permission,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::set_tray_visible,
            commands::settings::set_titlebar_color,
            commands::settings::update_hotkey,
            commands::settings::get_hotkey,
            commands::settings::start_hotkey_recording,
            commands::settings::stop_hotkey_recording,
            commands::settings::get_autostart,
            commands::settings::set_autostart,
            commands::settings::confirm_recording,
            commands::settings::cancel_recording,
        ])
        // ===== 应用初始化 =====
        .setup(|app| {
            let app_handle = app.handle().clone();

            // 加载持久化设置
            let settings = utils::store::load_settings();
            log::info!("加载设置: app_id={}", settings.app_id);

            // 如果持久化配置有效，使用它；否则尝试加载环境变量
            if !settings.app_id.is_empty() && !settings.access_token.is_empty() {
                let app_state = app_handle.state::<AppState>();
                app_state.set_asr_config(commands::asr::AsrConfig {
                    app_id: settings.app_id.clone(),
                    access_token: settings.access_token.clone(),
                    resource_id: settings.resource_id.clone(),
                });
                log::info!("使用持久化配置: app_id={}", settings.app_id);
            } else {
                // 回退到环境变量配置
                utils::config::load_config(&app_handle)?;
            }

            // 根据设置决定是否创建托盘图标
            if settings.show_tray_icon {
                create_tray_icon(&app_handle)?;
            }

            // 设置主窗口标题栏颜色（根据深色模式设置）
            windows::main_window::set_titlebar_color(&app_handle, settings.dark_mode);

            // 加载热键配置
            services::hotkey::update_hotkey_config(settings.hotkey.clone(), settings.hands_free_hotkey.clone());
            log::info!("热键配置已加载: {:?}", settings.hotkey);

            // 初始化浮动窗口（但先不显示）
            windows::floating::create_floating_window(&app_handle)?;

            // 初始化 PushToTalk 编排器
            let orchestrator = PushToTalkOrchestrator::new(app_handle.clone())
                .map_err(|e| Box::new(std::io::Error::new(std::io::ErrorKind::Other, e)))?;

            // 从 AppState 获取配置并设置到编排器
            let app_state = app_handle.state::<AppState>();
            if let Some(config) = app_state.get_asr_config() {
                // 使用 block_on 在 setup 中同步执行异步代码
                tauri::async_runtime::block_on(async {
                    orchestrator.set_asr_config(config).await;
                });
            }

            // 存储编排器到状态
            let orchestrator_state = app_handle.state::<OrchestratorState>();
            tauri::async_runtime::block_on(async {
                let mut guard = orchestrator_state.lock().await;
                *guard = Some(orchestrator);
            });

            // 初始化全局热键监听
            services::hotkey::register_hotkeys(&app_handle)?;

            // 监听热键事件并触发 push-to-talk
            setup_hotkey_handlers(&app_handle);

            log::info!("MicFlow 初始化完成");
            log::info!("按住 Option 键开始录音，松开后自动输入到光标位置");

            // 监听主窗口事件，正确追踪窗口可见状态
            if let Some(main_window) = app_handle.get_webview_window("main") {
                let main_window_clone = main_window.clone();
                main_window.on_window_event(move |event| {
                    match event {
                        WindowEvent::CloseRequested { api, .. } => {
                            // 阻止真正关闭，只隐藏窗口
                            api.prevent_close();
                            let _ = main_window_clone.hide();
                            SETTINGS_WINDOW_VISIBLE.store(false, Ordering::SeqCst);
                            log::debug!("设置窗口已隐藏（关闭请求）");
                        }
                        WindowEvent::Focused(false) => {
                            // 窗口失去焦点时也可以选择隐藏，但这里先不做
                            // 只更新可见状态在实际隐藏时
                        }
                        _ => {}
                    }
                });
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building MicFlow")
        .run(|app_handle, event| {
            // macOS: 点击 Dock 图标时显示设置窗口
            if let tauri::RunEvent::Reopen { .. } = event {
                if let Some(window) = app_handle.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                    SETTINGS_WINDOW_VISIBLE.store(true, Ordering::SeqCst);
                }
            }
        });
}

/// 显示设置窗口（同时更新全局标记）
fn show_settings_window(app_handle: &tauri::AppHandle) {
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
        SETTINGS_WINDOW_VISIBLE.store(true, Ordering::SeqCst);
    }
}

/// 创建托盘图标（带菜单）
pub fn create_tray_icon(app_handle: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    // 创建菜单项
    let settings_item = MenuItemBuilder::with_id("settings", "打开设置").build(app_handle)?;
    let restart_item = MenuItemBuilder::with_id("restart", "重启").build(app_handle)?;
    let quit_item = MenuItemBuilder::with_id("quit", "退出").build(app_handle)?;

    // 创建菜单
    let menu = MenuBuilder::new(app_handle)
        .item(&settings_item)
        .separator()
        .item(&restart_item)
        .item(&quit_item)
        .build()?;

    let app_handle_menu = app_handle.clone();

    let tray = TrayIconBuilder::new()
        .icon(app_handle.default_window_icon().unwrap().clone())
        .icon_as_template(true)
        .tooltip("MicFlow")
        .menu(&menu)
        .on_menu_event(move |app, event| {
            match event.id().as_ref() {
                "settings" => {
                    show_settings_window(&app_handle_menu);
                }
                "restart" => {
                    log::info!("用户请求重启应用");
                    app.restart();
                }
                "quit" => {
                    log::info!("用户请求退出应用");
                    app.exit(0);
                }
                _ => {}
            }
        })
        .build(app_handle)?;

    // 保存托盘 ID 到状态
    let tray_state = app_handle.state::<Arc<TrayState>>();
    tauri::async_runtime::block_on(async {
        let mut guard = tray_state.tray_id.lock().await;
        *guard = Some(tray.id().clone());
    });

    log::info!("托盘图标已创建");
    Ok(())
}

/// 设置热键事件处理器
fn setup_hotkey_handlers(app_handle: &tauri::AppHandle) {
    let app_handle_pressed = app_handle.clone();
    let app_handle_released = app_handle.clone();
    let app_handle_cancelled = app_handle.clone();

    // 热键按下 -> 开始 push-to-talk
    app_handle.listen("hotkey:pressed", move |_event| {
        let app = app_handle_pressed.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<OrchestratorState>();
            let guard = state.lock().await;
            if let Some(ref orchestrator) = *guard {
                if let Err(e) = orchestrator.start().await {
                    log::error!("Push-to-Talk 启动失败: {}", e);
                    let _ = app.emit("asr:error", e);
                }
            }
        });
    });

    // 热键松开 -> 停止 push-to-talk
    app_handle.listen("hotkey:released", move |_event| {
        let app = app_handle_released.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<OrchestratorState>();
            let guard = state.lock().await;
            if let Some(ref orchestrator) = *guard {
                if !orchestrator.is_active() {
                    return;
                }
                if let Err(e) = orchestrator.stop().await {
                    log::error!("Push-to-Talk 停止失败: {}", e);
                    let _ = app.emit("asr:error", e);
                }
            }
        });
    });

    // 热键取消 -> 取消 push-to-talk（按键时间太短）
    app_handle.listen("hotkey:cancelled", move |_event| {
        let app = app_handle_cancelled.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<OrchestratorState>();
            let guard = state.lock().await;
            if let Some(ref orchestrator) = *guard {
                if orchestrator.is_active() {
                    orchestrator.cancel().await;
                }
            }
        });
    });
}
