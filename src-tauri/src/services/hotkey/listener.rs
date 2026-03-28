// 全局热键监听器 - 支持动态配置
// 支持单修饰键和组合键模式
// 注意：由于 rdev::grab 在 macOS 上处理 fn 键时会崩溃（TSMGetInputSourceProperty
// 必须在主线程调用），这里使用 listen 模式

use super::config::{HotkeyConfig, ModifierKey, RegularKey};
use rdev::{listen, Event, EventType, Key};
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::RwLock;
use std::thread;
use tauri::{AppHandle, Emitter};

/// 配置常量
mod consts {
    /// 防抖时间（毫秒）- 防止按键重复触发
    pub const DEBOUNCE_MS: u64 = 50;

    /// 最小录音时长（毫秒）- 忽略太短的按键
    pub const MIN_RECORDING_MS: u64 = 200;
}

// ===== 全局状态 =====

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HotkeyMode {
    None,
    Ptt,
    HandsFree,
}

/// 当前热键配置 (PTT)
static HOTKEY_CONFIG: RwLock<Option<HotkeyConfig>> = RwLock::new(None);

/// 免提热键配置
static HANDS_FREE_CONFIG: RwLock<Option<HotkeyConfig>> = RwLock::new(None);

/// 当前按下的修饰键
static PRESSED_MODIFIERS: RwLock<Option<HashSet<ModifierKey>>> = RwLock::new(None);

/// 当前按下的常规键
static PRESSED_KEY: RwLock<Option<RegularKey>> = RwLock::new(None);

/// 当前激活的模式
static CURRENT_MODE: RwLock<HotkeyMode> = RwLock::new(HotkeyMode::None);

/// 上次按键时间（用于防抖）
static LAST_KEY_DOWN_TIME: AtomicU64 = AtomicU64::new(0);
static LAST_KEY_UP_TIME: AtomicU64 = AtomicU64::new(0);

/// 热键激活时的时间戳
static HOTKEY_ACTIVE_TIMESTAMP: AtomicU64 = AtomicU64::new(0);

/// 是否处于录制模式（用于设置界面录入快捷键）
static IS_RECORDING_MODE: AtomicBool = AtomicBool::new(false);

/// 录制模式下按下的修饰键
static RECORDING_MODIFIERS: RwLock<Option<HashSet<ModifierKey>>> = RwLock::new(None);

/// 用于发送录制事件的 AppHandle
static RECORDING_APP_HANDLE: RwLock<Option<AppHandle>> = RwLock::new(None);

// ===== 公共 API =====

/// 更新热键配置
pub fn update_hotkey_config(ptt_config: HotkeyConfig, hands_free_config: Option<HotkeyConfig>) {
    log::info!(
        "更新热键配置: PTT={:?}, HandsFree={:?}",
        ptt_config,
        hands_free_config
    );
    if let Ok(mut guard) = HOTKEY_CONFIG.write() {
        *guard = Some(ptt_config);
    }
    if let Ok(mut guard) = HANDS_FREE_CONFIG.write() {
        *guard = hands_free_config;
    }
}

/// 获取当前热键配置 (PTT)
pub fn get_hotkey_config() -> HotkeyConfig {
    HOTKEY_CONFIG
        .read()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_default()
}

/// 获取当前免提热键配置
pub fn get_hands_free_config() -> Option<HotkeyConfig> {
    HANDS_FREE_CONFIG
        .read()
        .ok()
        .and_then(|guard| guard.clone())
}

/// 开始录制模式
pub fn start_recording_mode(app_handle: AppHandle) {
    log::info!("开始热键录制模式");

    // 保存 app_handle 用于发送事件
    if let Ok(mut guard) = RECORDING_APP_HANDLE.write() {
        *guard = Some(app_handle);
    }

    // 初始化录制状态
    if let Ok(mut guard) = RECORDING_MODIFIERS.write() {
        *guard = Some(HashSet::new());
    }

    IS_RECORDING_MODE.store(true, Ordering::SeqCst);
}

/// 停止录制模式
pub fn stop_recording_mode() {
    log::info!("停止热键录制模式");
    IS_RECORDING_MODE.store(false, Ordering::SeqCst);

    // 清理录制状态
    if let Ok(mut guard) = RECORDING_MODIFIERS.write() {
        *guard = Some(HashSet::new());
    }
    if let Ok(mut guard) = RECORDING_APP_HANDLE.write() {
        *guard = None;
    }
}

/// 检查是否处于录制模式
#[allow(dead_code)]
pub fn is_recording_mode() -> bool {
    IS_RECORDING_MODE.load(Ordering::SeqCst)
}

/// 注册全局热键监听器
pub fn register_hotkeys(app_handle: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    log::info!("注册全局热键监听器 (rdev::listen)...");

    // 初始化按下的修饰键集合
    if let Ok(mut guard) = PRESSED_MODIFIERS.write() {
        *guard = Some(HashSet::new());
    }

    // 初始化录制模式的修饰键集合
    if let Ok(mut guard) = RECORDING_MODIFIERS.write() {
        *guard = Some(HashSet::new());
    }

    let app_handle = app_handle.clone();

    // 在新线程中运行键盘监听（rdev::listen 是阻塞的）
    thread::spawn(move || {
        log::info!("热键监听线程已启动");

        let app_handle_for_callback = app_handle.clone();

        if let Err(e) = listen(move |event: Event| {
            // 用 catch_unwind 包裹，防止 panic 导致整个进程崩溃
            let _ = catch_unwind(AssertUnwindSafe(|| {
                handle_keyboard_event(&event, &app_handle_for_callback);
            }));
        }) {
            log::error!("rdev 键盘监听错误: {:?}", e);
        }
    });

    log::info!("全局热键注册成功（使用动态配置）");
    Ok(())
}

/// 检查热键监听是否正在运行
#[allow(dead_code)]
pub fn is_listening() -> bool {
    true
}

/// 检查是否正在按住热键
#[allow(dead_code)]
pub fn get_current_mode() -> HotkeyMode {
    CURRENT_MODE
        .read()
        .ok()
        .map(|m| *m)
        .unwrap_or(HotkeyMode::None)
}

/// 重置当前模式（从 UI 取消/确认录音时调用）
pub fn reset_current_mode() {
    log::info!("重置热键模式");
    if let Ok(mut guard) = CURRENT_MODE.write() {
        *guard = HotkeyMode::None;
    }
}

// ===== 内部实现 =====

/// 获取当前时间戳（毫秒）
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 处理键盘事件
fn handle_keyboard_event(event: &Event, app_handle: &AppHandle) {
    // 如果处于录制模式，走录制流程
    if IS_RECORDING_MODE.load(Ordering::SeqCst) {
        handle_recording_event(event);
        return;
    }

    match event.event_type {
        EventType::KeyPress(key) => handle_key_press(key, app_handle),
        EventType::KeyRelease(key) => handle_key_release(key, app_handle),
        _ => {}
    }
}

/// 处理录制模式下的键盘事件
fn handle_recording_event(event: &Event) {
    match event.event_type {
        EventType::KeyPress(key) => {
            // 尝试识别为修饰键
            if let Some(modifier) = ModifierKey::from_rdev_key(key) {
                add_recording_modifier(modifier);
                emit_recording_update();
            }
            // 尝试识别为常规键
            else if let Some(regular_key) = RegularKey::from_rdev_key(key) {
                // 按下常规键时，如果有修饰键就完成录制
                let modifiers = get_recording_modifiers();
                if !modifiers.is_empty() {
                    emit_recording_complete(modifiers, Some(regular_key));
                } else {
                    // 没有修饰键，发送提示
                    emit_recording_update();
                }
            }
        }
        EventType::KeyRelease(key) => {
            // 尝试识别为修饰键
            if let Some(modifier) = ModifierKey::from_rdev_key(key) {
                let had_modifier = has_recording_modifier(modifier);
                remove_recording_modifier(modifier);

                // 如果所有修饰键都松开了，且之前有按过修饰键，完成录制（仅修饰键模式）
                let remaining = get_recording_modifiers();
                if remaining.is_empty() && had_modifier {
                    // 使用刚刚松开的这个修饰键作为配置
                    let mut mods = HashSet::new();
                    mods.insert(modifier);
                    emit_recording_complete(mods, None);
                } else {
                    emit_recording_update();
                }
            }
        }
        _ => {}
    }
}

/// 发送录制更新事件（显示当前按下的键）
fn emit_recording_update() {
    let modifiers = get_recording_modifiers();
    let config = HotkeyConfig {
        modifiers: modifiers.into_iter().collect(),
        key: None,
    };

    if let Ok(guard) = RECORDING_APP_HANDLE.read() {
        if let Some(ref app_handle) = *guard {
            let _ = app_handle.emit("hotkey:recording_update", config);
        }
    }
}

/// 发送录制完成事件
fn emit_recording_complete(modifiers: HashSet<ModifierKey>, key: Option<RegularKey>) {
    let config = HotkeyConfig {
        modifiers: modifiers.into_iter().collect(),
        key,
    };

    log::info!("热键录制完成: {:?}", config);

    if let Ok(guard) = RECORDING_APP_HANDLE.read() {
        if let Some(ref app_handle) = *guard {
            let _ = app_handle.emit("hotkey:recording_complete", config);
        }
    }

    // 自动停止录制模式
    stop_recording_mode();
}

/// 添加录制模式下的修饰键
fn add_recording_modifier(modifier: ModifierKey) {
    if let Ok(mut guard) = RECORDING_MODIFIERS.write() {
        if let Some(ref mut set) = *guard {
            set.insert(modifier);
        }
    }
}

/// 移除录制模式下的修饰键
fn remove_recording_modifier(modifier: ModifierKey) {
    if let Ok(mut guard) = RECORDING_MODIFIERS.write() {
        if let Some(ref mut set) = *guard {
            set.remove(&modifier);
        }
    }
}

/// 检查是否有某个录制修饰键
fn has_recording_modifier(modifier: ModifierKey) -> bool {
    RECORDING_MODIFIERS
        .read()
        .ok()
        .and_then(|guard| guard.as_ref().map(|set| set.contains(&modifier)))
        .unwrap_or(false)
}

/// 获取录制模式下的修饰键
fn get_recording_modifiers() -> HashSet<ModifierKey> {
    RECORDING_MODIFIERS
        .read()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_default()
}

/// 处理按键按下
fn handle_key_press(key: Key, app_handle: &AppHandle) {
    // 尝试识别为修饰键
    if let Some(modifier) = ModifierKey::from_rdev_key(key) {
        add_pressed_modifier(modifier);
    }
    // 尝试识别为常规键
    else if let Some(regular_key) = RegularKey::from_rdev_key(key) {
        set_pressed_key(Some(regular_key));
    } else {
        return;
    }

    let current_mode = get_current_mode();
    let now = now_ms();
    let last_down = LAST_KEY_DOWN_TIME.load(Ordering::SeqCst);

    // 防抖
    if now - last_down < consts::DEBOUNCE_MS {
        return;
    }

    match current_mode {
        HotkeyMode::None => {
            // 检查是否匹配 PTT
            if check_hotkey_match(get_hotkey_config()) {
                activate_mode(HotkeyMode::Ptt, now, app_handle);
            }
            // 检查是否匹配 HandsFree
            else if let Some(hf_config) = get_hands_free_config() {
                if check_hotkey_match(hf_config) {
                    activate_mode(HotkeyMode::HandsFree, now, app_handle);
                }
            }
        }
        HotkeyMode::HandsFree => {
            // 在免提模式下，检测到免提热键或 PTT 热键 -> 停止录音
            let should_stop = {
                // 检查是否匹配 PTT 热键
                if check_hotkey_match(get_hotkey_config()) {
                    log::info!("免提模式下检测到 PTT 热键，停止录音");
                    true
                }
                // 检查是否匹配免提热键
                else if let Some(hf_config) = get_hands_free_config() {
                    if check_hotkey_match(hf_config) {
                        now - HOTKEY_ACTIVE_TIMESTAMP.load(Ordering::SeqCst) > 500
                    } else {
                        false
                    }
                } else {
                    false
                }
            };

            if should_stop {
                deactivate_mode(now, app_handle);
            }
        }
        HotkeyMode::Ptt => {
            // PTT 模式下，忽略其他按键
        }
    }
}

/// 激活模式
fn activate_mode(mode: HotkeyMode, now: u64, app_handle: &AppHandle) {
    if let Ok(mut guard) = CURRENT_MODE.write() {
        *guard = mode;
    }
    LAST_KEY_DOWN_TIME.store(now, Ordering::SeqCst);
    HOTKEY_ACTIVE_TIMESTAMP.store(now, Ordering::SeqCst);

    log::info!("热键激活 ({:?}) - 开始录音", mode);
    if let Err(e) = app_handle.emit("hotkey:pressed", mode) {
        log::error!("发送 hotkey:pressed 事件失败: {}", e);
    }
}

/// 停止模式
fn deactivate_mode(now: u64, app_handle: &AppHandle) {
    let mode = get_current_mode();
    if mode == HotkeyMode::None {
        return;
    }

    if let Ok(mut guard) = CURRENT_MODE.write() {
        *guard = HotkeyMode::None;
    }
    LAST_KEY_UP_TIME.store(now, Ordering::SeqCst);

    let active_time = HOTKEY_ACTIVE_TIMESTAMP.load(Ordering::SeqCst);
    let duration = now - active_time;

    // 检查最小录音时长
    if duration < consts::MIN_RECORDING_MS {
        log::debug!("录音时长太短 ({}ms)，取消", duration);
        if let Err(e) = app_handle.emit("hotkey:cancelled", ()) {
            log::error!("发送 hotkey:cancelled 事件失败: {}", e);
        }
        return;
    }

    log::info!("热键松开/停止 ({:?}) - 停止录音 (时长 {}ms)", mode, duration);
    if let Err(e) = app_handle.emit("hotkey:released", ()) {
        log::error!("发送 hotkey:released 事件失败: {}", e);
    }
}

/// 处理按键松开
fn handle_key_release(key: Key, app_handle: &AppHandle) {
    // 尝试识别为修饰键
    if let Some(modifier) = ModifierKey::from_rdev_key(key) {
        remove_pressed_modifier(modifier);
    }
    // 尝试识别为常规键
    else if let Some(regular_key) = RegularKey::from_rdev_key(key) {
        if get_pressed_key() == Some(regular_key) {
            set_pressed_key(None);
        }
    } else {
        return;
    }

    let current_mode = get_current_mode();

    // 只有 PTT 模式需要在松开时停止
    if current_mode == HotkeyMode::Ptt {
        if !check_hotkey_match(get_hotkey_config()) {
            let now = now_ms();
            deactivate_mode(now, app_handle);
        }
    }

    // HandsFree 模式在 KeyRelease 时不做动作，等待下一次 KeyPress 来切换
}

/// 检查当前按键状态是否匹配指定热键配置
fn check_hotkey_match(config: HotkeyConfig) -> bool {
    // 获取当前按下的修饰键
    let pressed_modifiers = PRESSED_MODIFIERS
        .read()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_default();

    // 获取当前按下的常规键
    let pressed_key = get_pressed_key();

    // 检查修饰键是否完全匹配
    let config_modifier_set: HashSet<ModifierKey> = config.modifiers.iter().cloned().collect();
    if pressed_modifiers != config_modifier_set {
        return false;
    }

    // 检查常规键
    match (&config.key, &pressed_key) {
        (Some(required_key), Some(actual_key)) => required_key == actual_key,
        (Some(_), None) => false,
        (None, _) => true,
    }
}

/// 添加按下的修饰键
fn add_pressed_modifier(modifier: ModifierKey) {
    if let Ok(mut guard) = PRESSED_MODIFIERS.write() {
        if let Some(ref mut set) = *guard {
            remove_same_side_family(set, modifier);
            set.insert(modifier);
        }
    }
}

/// 移除按下的修饰键
fn remove_pressed_modifier(modifier: ModifierKey) {
    if let Ok(mut guard) = PRESSED_MODIFIERS.write() {
        if let Some(ref mut set) = *guard {
            set.remove(&modifier);
        }
    }
}

/// 设置按下的常规键
fn set_pressed_key(key: Option<RegularKey>) {
    if let Ok(mut guard) = PRESSED_KEY.write() {
        *guard = key;
    }
}

/// 获取按下的常规键
fn get_pressed_key() -> Option<RegularKey> {
    PRESSED_KEY
        .read()
        .ok()
        .and_then(|guard| guard.clone())
}

fn remove_same_side_family(set: &mut HashSet<ModifierKey>, modifier: ModifierKey) {
    match modifier {
        ModifierKey::MetaLeft | ModifierKey::MetaRight => {
            set.remove(&ModifierKey::MetaLeft);
            set.remove(&ModifierKey::MetaRight);
        }
        ModifierKey::AltLeft | ModifierKey::AltRight => {
            set.remove(&ModifierKey::AltLeft);
            set.remove(&ModifierKey::AltRight);
        }
        ModifierKey::ControlLeft | ModifierKey::ControlRight => {
            set.remove(&ModifierKey::ControlLeft);
            set.remove(&ModifierKey::ControlRight);
        }
        ModifierKey::ShiftLeft | ModifierKey::ShiftRight => {
            set.remove(&ModifierKey::ShiftLeft);
            set.remove(&ModifierKey::ShiftRight);
        }
        ModifierKey::Fn => {}
    }
}
