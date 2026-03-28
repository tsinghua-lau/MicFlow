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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::{Emitter, Listener, Manager, WindowEvent};
use tokio::sync::Mutex;

/// 全局 PushToTalk 编排器
pub type OrchestratorState = Arc<Mutex<Option<PushToTalkOrchestrator>>>;

/// 全局标记：设置窗口是否可见（线程安全，避免跨线程调用 AppKit API）
pub static SETTINGS_WINDOW_VISIBLE: AtomicBool = AtomicBool::new(false);
pub static MAIN_WINDOW_READY: AtomicBool = AtomicBool::new(false);
pub static PENDING_SHOW_SETTINGS: AtomicBool = AtomicBool::new(false);
pub static MAIN_WINDOW_RELOADING: AtomicBool = AtomicBool::new(false);
/// reload 开始的时间戳（epoch millis），用于检测 reload 超时
static RELOADING_SINCE: AtomicU64 = AtomicU64::new(0);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // ===== 插件注册 =====
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Debug)
                .build(),
        )
        // ===== 全局状态注册 =====
        .manage(AppState::new())
        .manage(Arc::new(Mutex::new(None::<PushToTalkOrchestrator>)) as OrchestratorState)
        .manage(Arc::new(TrayState::new()))
        // ===== 命令注册 =====
        .invoke_handler(tauri::generate_handler![
            notify_main_ready,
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
            // 同时强制隐藏，防止 macOS 窗口状态恢复在页面加载完成前将窗口显示为白屏
            if let Some(main_window) = app_handle.get_webview_window("main") {
                let _ = main_window.hide();
                attach_main_window_handlers(&main_window);
            }

            // 前端主页面挂载完成后再允许显示设置窗口
            let app_handle_ready = app_handle.clone();
            app_handle.listen("main:ready", move |_event| {
                handle_main_window_ready(&app_handle_ready);
            });

            // 兜底健康检查：若 1.5s 内页面仍未就绪（如重启后 IPC 竞态导致 notify_main_ready 静默失败），
            // 主动触发 reload，让前端重新调用 notify_main_ready
            let app_handle_health = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(tokio::time::Duration::from_millis(1500)).await;
                if !MAIN_WINDOW_READY.load(Ordering::SeqCst)
                    && !MAIN_WINDOW_RELOADING.swap(true, Ordering::SeqCst)
                {
                    log::info!("健康检查：页面 1.5s 未就绪，触发 reload");
                    RELOADING_SINCE.store(now_millis(), Ordering::SeqCst);
                    if let Some(win) = app_handle_health.get_webview_window("main") {
                        if let Err(e) = win.reload() {
                            log::error!("健康检查 reload 失败: {}", e);
                            MAIN_WINDOW_RELOADING.store(false, Ordering::SeqCst);
                        }
                    } else {
                        MAIN_WINDOW_RELOADING.store(false, Ordering::SeqCst);
                    }
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building MicFlow")
        .run(|app_handle, event| {
            // macOS: 点击 Dock 图标时显示设置窗口
            if let tauri::RunEvent::Reopen { .. } = event {
                show_settings_window(app_handle);
            }
        });
}

#[tauri::command]
fn notify_main_ready(app_handle: tauri::AppHandle) {
    log::info!("收到设置窗口就绪命令");
    handle_main_window_ready(&app_handle);
}

fn handle_main_window_ready(app_handle: &tauri::AppHandle) {
    MAIN_WINDOW_READY.store(true, Ordering::SeqCst);
    MAIN_WINDOW_RELOADING.store(false, Ordering::SeqCst);
    RELOADING_SINCE.store(0, Ordering::SeqCst);
    log::info!("设置窗口前端已就绪");

    if PENDING_SHOW_SETTINGS.swap(false, Ordering::SeqCst) {
        show_settings_window_after_ready(app_handle);
    }
}

/// 获取当前时间的 epoch 毫秒
fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 显示设置窗口（同时更新全局标记）
fn show_settings_window(app_handle: &tauri::AppHandle) {
    if let Some(window) = app_handle.get_webview_window("main") {
        let is_visible = window.is_visible().unwrap_or(false);
        let ready = MAIN_WINDOW_READY.load(Ordering::SeqCst);
        let reloading = MAIN_WINDOW_RELOADING.load(Ordering::SeqCst);
        log::info!("请求显示设置窗口: ready={}, visible={}, reloading={}", ready, is_visible, reloading);

        // 已可见：激活应用并聚焦窗口
        if is_visible {
            activate_and_focus(app_handle);
            return;
        }

        // 页面已就绪：直接显示，不会有白屏
        if ready {
            show_settings_window_after_ready(app_handle);
            return;
        }

        // 检测 reload 超时（超过 5 秒视为卡死，强制重置并直接显示）
        if reloading {
            let since = RELOADING_SINCE.load(Ordering::SeqCst);
            if since > 0 && now_millis().saturating_sub(since) > 5000 {
                log::warn!("reload 超时（超过 5 秒），强制重置状态并直接显示");
                MAIN_WINDOW_RELOADING.store(false, Ordering::SeqCst);
                PENDING_SHOW_SETTINGS.store(false, Ordering::SeqCst);
                MAIN_WINDOW_READY.store(true, Ordering::SeqCst);
                show_settings_window_after_ready(app_handle);
                return;
            }
        }

        // 页面尚未就绪（IPC 竞态或首次加载未完成）：
        // 触发 reload 让 WebKit 重新走完整加载流程，reload 完成后
        // 前端会重新调用 notify_main_ready，届时再显示窗口（无白屏）
        PENDING_SHOW_SETTINGS.store(true, Ordering::SeqCst);
        if !MAIN_WINDOW_RELOADING.swap(true, Ordering::SeqCst) {
            RELOADING_SINCE.store(now_millis(), Ordering::SeqCst);
            log::info!("页面未就绪，触发 reload 以修复 IPC 竞态");
            if let Err(e) = window.reload() {
                log::error!("reload 失败，回退到直接显示: {}", e);
                MAIN_WINDOW_RELOADING.store(false, Ordering::SeqCst);
                PENDING_SHOW_SETTINGS.store(false, Ordering::SeqCst);
                show_settings_window_after_ready(app_handle);
            }
        }
        // 正在 reload 中：PENDING 已设置，等 notify_main_ready 回调
        return;
    }

    // 窗口不存在（已被销毁），重建后再显示
    log::info!("主窗口不存在，重建主窗口");
    PENDING_SHOW_SETTINGS.store(true, Ordering::SeqCst);
    MAIN_WINDOW_READY.store(false, Ordering::SeqCst);
    MAIN_WINDOW_RELOADING.store(true, Ordering::SeqCst);

    match windows::main_window::recreate_main_window(app_handle) {
        Ok(new_window) => {
            attach_main_window_handlers(&new_window);
            let settings = utils::store::load_settings();
            windows::main_window::set_titlebar_color(app_handle, settings.dark_mode);
        }
        Err(e) => {
            log::error!("{}", e);
            MAIN_WINDOW_RELOADING.store(false, Ordering::SeqCst);
            PENDING_SHOW_SETTINGS.store(false, Ordering::SeqCst);
        }
    }
}

fn show_settings_window_after_ready(app_handle: &tauri::AppHandle) {
    if let Some(window) = app_handle.get_webview_window("main") {
        // macOS: 必须先激活应用，否则从托盘菜单调用时窗口可能显示在其他窗口后面
        activate_app();
        if let Err(e) = window.show() {
            log::error!("显示设置窗口失败: {}", e);
        }
        if let Err(e) = window.set_focus() {
            log::error!("聚焦设置窗口失败: {}", e);
        }
        SETTINGS_WINDOW_VISIBLE.store(true, Ordering::SeqCst);
        log::info!("设置窗口已显示");
    } else {
        log::error!("show_settings_window_after_ready: 主窗口不存在");
    }
}

/// 激活应用并聚焦已可见的窗口
fn activate_and_focus(app_handle: &tauri::AppHandle) {
    activate_app();
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.set_focus();
    }
}

/// macOS: 激活当前应用（将应用带到前台）
#[cfg(target_os = "macos")]
fn activate_app() {
    use cocoa::base::nil;
    use objc::{class, msg_send, sel, sel_impl};
    unsafe {
        let ns_app: cocoa::base::id = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![ns_app, activateIgnoringOtherApps: true];
    }
}

#[cfg(not(target_os = "macos"))]
fn activate_app() {}

fn attach_main_window_handlers(main_window: &tauri::WebviewWindow) {
    let main_window_clone = main_window.clone();
    main_window.on_window_event(move |event| {
        match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = main_window_clone.hide();
                SETTINGS_WINDOW_VISIBLE.store(false, Ordering::SeqCst);
                log::debug!("设置窗口已隐藏（关闭请求）");
            }
            WindowEvent::Destroyed => {
                SETTINGS_WINDOW_VISIBLE.store(false, Ordering::SeqCst);
                MAIN_WINDOW_READY.store(false, Ordering::SeqCst);
                log::debug!("设置窗口已销毁");
            }
            WindowEvent::Focused(false) => {}
            _ => {}
        }
    });
}

/// 构建托盘图标实例（不存入状态，供调用者自行管理）
pub fn build_tray_icon(app_handle: &tauri::AppHandle) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    // 创建菜单项
    let settings_item = MenuItemBuilder::with_id("settings", "打开设置").build(app_handle)?;
    let quit_item = MenuItemBuilder::with_id("quit", "退出").build(app_handle)?;

    // 创建菜单
    let menu = MenuBuilder::new(app_handle)
        .item(&settings_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let app_handle_menu = app_handle.clone();

    TrayIconBuilder::new()
        .icon(app_handle.default_window_icon().unwrap().clone())
        .icon_as_template(true)
        .tooltip("MicFlow")
        .menu(&menu)
        .on_menu_event(move |app, event| {
            log::info!("托盘菜单事件: id={}", event.id().as_ref());
            match event.id().as_ref() {
                "settings" => {
                    show_settings_window(&app_handle_menu);
                }
                "quit" => {
                    log::info!("用户请求退出应用");
                    app.exit(0);
                }
                _ => {}
            }
        })
        .build(app_handle)
        .map_err(|e| e.into())
}

/// 创建托盘图标（带菜单）
pub fn create_tray_icon(app_handle: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let tray = build_tray_icon(app_handle)?;

    let tray_state = app_handle.state::<Arc<TrayState>>();
    tauri::async_runtime::block_on(async {
        let mut guard = tray_state.tray.lock().await;
        *guard = Some(tray);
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
            if crate::services::hotkey::is_recording_mode() {
                log::debug!("当前处于快捷键录制模式，忽略 hotkey:pressed");
                return;
            }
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
            if crate::services::hotkey::is_recording_mode() {
                log::debug!("当前处于快捷键录制模式，忽略 hotkey:released");
                return;
            }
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
            if crate::services::hotkey::is_recording_mode() {
                log::debug!("当前处于快捷键录制模式，忽略 hotkey:cancelled");
                return;
            }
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
