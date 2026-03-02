// 设置相关命令 - 供前端 invoke 调用

use crate::services::hotkey::{self, HotkeyConfig};
use crate::utils::store::{self, AppSettings};
use std::sync::Arc;
use tauri::{AppHandle, State};
use tokio::sync::Mutex;

/// 托盘状态（用于控制托盘图标显示/隐藏）
pub struct TrayState {
    pub tray_id: Mutex<Option<tauri::tray::TrayIconId>>,
}

impl TrayState {
    pub fn new() -> Self {
        Self {
            tray_id: Mutex::new(None),
        }
    }
}

impl Default for TrayState {
    fn default() -> Self {
        Self::new()
    }
}

/// 获取所有设置
#[tauri::command]
pub fn get_settings(app_state: State<'_, crate::state::AppState>) -> AppSettings {
    let mut settings = store::load_settings();

    // 如果文件中没有 ASR 配置，尝试从 AppState（环境变量加载的）获取
    if settings.app_id.is_empty() || settings.access_token.is_empty() {
        if let Some(config) = app_state.get_asr_config() {
            settings.app_id = config.app_id;
            settings.access_token = config.access_token;
            if !config.resource_id.is_empty() {
                settings.resource_id = config.resource_id;
            }
        }
    }

    settings
}

/// 保存设置
#[tauri::command]
pub async fn save_settings(
    settings: AppSettings,
    app_state: State<'_, crate::state::AppState>,
    orchestrator_state: State<'_, crate::OrchestratorState>,
) -> Result<(), String> {
    log::info!("命令: save_settings, app_id={}", settings.app_id);

    // 保存到文件
    store::save_settings(&settings)?;

    // 同步热键配置到监听器
    hotkey::update_hotkey_config(settings.hotkey.clone(), settings.hands_free_hotkey.clone());

    // 同步到 ASR 配置
    if !settings.app_id.is_empty() && !settings.access_token.is_empty() {
        app_state.set_asr_config(crate::commands::asr::AsrConfig {
            app_id: settings.app_id.clone(),
            access_token: settings.access_token.clone(),
            resource_id: settings.resource_id.clone(),
        });

        // 同步到编排器
        let guard = orchestrator_state.lock().await;
        if let Some(ref orchestrator) = *guard {
            orchestrator
                .set_asr_config(crate::commands::asr::AsrConfig {
                    app_id: settings.app_id,
                    access_token: settings.access_token,
                    resource_id: settings.resource_id,
                })
                .await;
        }
    }

    Ok(())
}

/// 更新热键配置（运行时立即生效）
#[tauri::command]
pub fn update_hotkey(config: HotkeyConfig) -> Result<(), String> {
    log::info!("命令: update_hotkey, config={:?}", config);

    if !config.is_valid() {
        return Err("热键配置无效：至少需要一个修饰键".to_string());
    }

    // 获取当前的免提配置，避免覆盖
    let hands_free = hotkey::get_hands_free_config();
    hotkey::update_hotkey_config(config, hands_free);
    Ok(())
}

/// 获取当前热键配置
#[tauri::command]
pub fn get_hotkey() -> HotkeyConfig {
    hotkey::get_hotkey_config()
}

/// 开始热键录制模式
#[tauri::command]
pub fn start_hotkey_recording(app_handle: AppHandle) {
    log::info!("命令: start_hotkey_recording");
    hotkey::start_recording_mode(app_handle);
}

/// 停止热键录制模式
#[tauri::command]
pub fn stop_hotkey_recording() {
    log::info!("命令: stop_hotkey_recording");
    hotkey::stop_recording_mode();
}

/// 设置托盘图标显示/隐藏
#[tauri::command]
pub async fn set_tray_visible(
    visible: bool,
    app_handle: AppHandle,
    tray_state: State<'_, Arc<TrayState>>,
) -> Result<(), String> {
    log::info!("命令: set_tray_visible, visible={}", visible);

    let tray_id_guard = tray_state.tray_id.lock().await;

    if visible {
        if let Some(ref id) = *tray_id_guard {
            // 托盘已存在，直接设为可见
            if let Some(tray) = app_handle.tray_by_id(id) {
                tray.set_visible(true)
                    .map_err(|e| format!("显示托盘图标失败: {}", e))?;
            }
        } else {
            // 托盘不存在，创建新的
            drop(tray_id_guard);
            crate::create_tray_icon(&app_handle)
                .map_err(|e| format!("创建托盘图标失败: {}", e))?;
        }
    } else if let Some(ref id) = *tray_id_guard {
        // 隐藏托盘图标
        if let Some(tray) = app_handle.tray_by_id(id) {
            tray.set_visible(false)
                .map_err(|e| format!("隐藏托盘图标失败: {}", e))?;
        }
    }

    Ok(())
}

/// 设置标题栏颜色（深色/浅色主题）
#[tauri::command]
pub fn set_titlebar_color(app_handle: AppHandle, dark: bool) {
    log::info!("命令: set_titlebar_color, dark={}", dark);
    crate::windows::main_window::set_titlebar_color(&app_handle, dark);
}

/// 获取开机启动状态
#[tauri::command]
pub fn get_autostart(app_handle: AppHandle) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app_handle.autolaunch();
    manager
        .is_enabled()
        .map_err(|e| format!("获取开机启动状态失败: {}", e))
}

/// 设置开机启动
#[tauri::command]
pub fn set_autostart(app_handle: AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    log::info!("命令: set_autostart, enabled={}", enabled);
    let manager = app_handle.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("启用开机启动失败: {}", e))
    } else {
        manager
            .disable()
            .map_err(|e| format!("禁用开机启动失败: {}", e))
    }
}

/// 确认录音（停止录音、获取结果、插入文本、关闭窗口）
/// 注意：从 UI 按钮触发时，浮动窗口可能已获得焦点，需要先隐藏窗口让焦点返回
#[tauri::command]
pub async fn confirm_recording(
    app_handle: AppHandle,
    orchestrator_state: State<'_, crate::OrchestratorState>,
) -> Result<(), String> {
    log::info!("命令: confirm_recording (UI触发)");

    // 重置热键模式
    hotkey::reset_current_mode();

    // 先隐藏浮动窗口
    let _ = crate::windows::floating::hide_floating_window(&app_handle);

    // 激活之前的应用（关键：点击按钮会让浮动窗口获得焦点，需要恢复）
    let _ = crate::windows::floating::activate_previous_app();

    // 等待焦点切换完成
    tokio::time::sleep(tokio::time::Duration::from_millis(150)).await;

    // 恢复主窗口（在前台应用切换完成后，此时主窗口会在后面）
    crate::windows::floating::restore_main_window_if_needed(&app_handle);

    // 停止录音并插入文本
    let guard = orchestrator_state.lock().await;
    if let Some(ref orchestrator) = *guard {
        if orchestrator.is_active() {
            orchestrator.stop().await?;
        }
    }
    Ok(())
}

/// 取消录音（停止录音、取消ASR、关闭窗口，不插入文本）
/// 注意：从 UI 按钮触发时，浮动窗口可能已获得焦点，需要先隐藏窗口让焦点返回
#[tauri::command]
pub async fn cancel_recording(
    app_handle: AppHandle,
    orchestrator_state: State<'_, crate::OrchestratorState>,
) -> Result<(), String> {
    log::info!("命令: cancel_recording (UI触发)");

    // 重置热键模式
    hotkey::reset_current_mode();

    // 先隐藏浮动窗口
    let _ = crate::windows::floating::hide_floating_window(&app_handle);

    // 激活之前的应用（关键：点击按钮会让浮动窗口获得焦点，需要恢复）
    let _ = crate::windows::floating::activate_previous_app();

    // 等待焦点切换完成
    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

    // 恢复主窗口（在前台应用切换完成后，此时主窗口会在后面）
    crate::windows::floating::restore_main_window_if_needed(&app_handle);

    let guard = orchestrator_state.lock().await;
    if let Some(ref orchestrator) = *guard {
        if orchestrator.is_active() {
            orchestrator.cancel().await;
        }
    }
    Ok(())
}
