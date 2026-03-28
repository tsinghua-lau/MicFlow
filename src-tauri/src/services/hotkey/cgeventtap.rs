// CGEventTap 热键监听器 - 使用 macOS 原生 API 实现事件拦截
// 基于 tauri-plugin-macos-input-monitor 的思路，扩展支持 KeyUp 事件
// 解决 rdev::listen 无法消费事件导致的按键重复和焦点丢失问题

use super::config::{HotkeyConfig, ModifierKey, RegularKey};
use std::collections::HashSet;
use std::os::raw::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::RwLock;
use std::thread;
use tauri::{AppHandle, Emitter};

// ===== CGEventTap FFI 类型定义 =====

type CGEventRef = *mut c_void;
type CGEventTapProxy = *mut c_void;
type CFMachPortRef = *mut c_void;
type CFRunLoopSourceRef = *mut c_void;
type CFAllocatorRef = *mut c_void;

// CoreGraphics C API 绑定
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: extern "C" fn(CGEventTapProxy, u32, CGEventRef, *mut c_void) -> CGEventRef,
        user_info: *mut c_void,
    ) -> CFMachPortRef;

    fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    fn CGEventGetFlags(event: CGEventRef) -> u64;
    fn CFMachPortCreateRunLoopSource(
        allocator: CFAllocatorRef,
        port: CFMachPortRef,
        order: i32,
    ) -> CFRunLoopSourceRef;
}

use core_foundation::base::TCFType;
use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop, CFRunLoopSource};

// ===== 常量定义 =====

mod consts {
    // CGEventTap 位置和选项
    pub const CG_HID_EVENT_TAP: u32 = 0; // 硬件级别拦截
    pub const CG_HEAD_INSERT_EVENT_TAP: u32 = 0; // 最高优先级
    pub const CG_EVENT_TAP_OPTION_DEFAULT: u32 = 0;

    // 事件类型
    pub const CG_EVENT_KEY_DOWN: u32 = 10;
    pub const CG_EVENT_KEY_UP: u32 = 11;
    pub const CG_EVENT_FLAGS_CHANGED: u32 = 12; // 修饰键变化
    pub const CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFFFFFE;
    pub const CG_EVENT_TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFFFFFF;

    // 事件字段
    pub const CG_KEYBOARD_EVENT_KEYCODE: u32 = 9;

    // 修饰键标志位
    pub const CMD_FLAG: u64 = 0x100000;
    pub const OPT_FLAG: u64 = 0x80000;
    pub const CTRL_FLAG: u64 = 0x40000;
    pub const SHIFT_FLAG: u64 = 0x20000;
    pub const FN_FLAG: u64 = 0x800000;

    // macOS 虚拟键码 - 字母键
    pub const KEY_A: i64 = 0;
    pub const KEY_B: i64 = 11;
    pub const KEY_C: i64 = 8;
    pub const KEY_D: i64 = 2;
    pub const KEY_E: i64 = 14;
    pub const KEY_F: i64 = 3;
    pub const KEY_G: i64 = 5;
    pub const KEY_H: i64 = 4;
    pub const KEY_I: i64 = 34;
    pub const KEY_J: i64 = 38;
    pub const KEY_K: i64 = 40;
    pub const KEY_L: i64 = 37;
    pub const KEY_M: i64 = 46;
    pub const KEY_N: i64 = 45;
    pub const KEY_O: i64 = 31;
    pub const KEY_P: i64 = 35;
    pub const KEY_Q: i64 = 12;
    pub const KEY_R: i64 = 15;
    pub const KEY_S: i64 = 1;
    pub const KEY_T: i64 = 17;
    pub const KEY_U: i64 = 32;
    pub const KEY_V: i64 = 9;
    pub const KEY_W: i64 = 13;
    pub const KEY_X: i64 = 7;
    pub const KEY_Y: i64 = 16;
    pub const KEY_Z: i64 = 6;

    // 数字键
    pub const KEY_0: i64 = 29;
    pub const KEY_1: i64 = 18;
    pub const KEY_2: i64 = 19;
    pub const KEY_3: i64 = 20;
    pub const KEY_4: i64 = 21;
    pub const KEY_5: i64 = 23;
    pub const KEY_6: i64 = 22;
    pub const KEY_7: i64 = 26;
    pub const KEY_8: i64 = 28;
    pub const KEY_9: i64 = 25;

    // 功能键
    pub const KEY_F1: i64 = 122;
    pub const KEY_F2: i64 = 120;
    pub const KEY_F3: i64 = 99;
    pub const KEY_F4: i64 = 118;
    pub const KEY_F5: i64 = 96;
    pub const KEY_F6: i64 = 97;
    pub const KEY_F7: i64 = 98;
    pub const KEY_F8: i64 = 100;
    pub const KEY_F9: i64 = 101;
    pub const KEY_F10: i64 = 109;
    pub const KEY_F11: i64 = 103;
    pub const KEY_F12: i64 = 111;

    // 特殊键
    pub const KEY_SPACE: i64 = 49;
    pub const KEY_RETURN: i64 = 36;
    pub const KEY_TAB: i64 = 48;
    pub const KEY_ESCAPE: i64 = 53;
    pub const KEY_BACKSPACE: i64 = 51;
    pub const KEY_DELETE: i64 = 117;
    pub const KEY_CMD_LEFT: i64 = 55;
    pub const KEY_CMD_RIGHT: i64 = 54;
    pub const KEY_SHIFT_LEFT: i64 = 56;
    pub const KEY_SHIFT_RIGHT: i64 = 60;
    pub const KEY_OPTION_LEFT: i64 = 58;
    pub const KEY_OPTION_RIGHT: i64 = 61;
    pub const KEY_CONTROL_LEFT: i64 = 59;
    pub const KEY_CONTROL_RIGHT: i64 = 62;
    pub const KEY_FN: i64 = 63;

    // 箭头键
    pub const KEY_UP: i64 = 126;
    pub const KEY_DOWN: i64 = 125;
    pub const KEY_LEFT: i64 = 123;
    pub const KEY_RIGHT: i64 = 124;

    // 标点/符号键
    pub const KEY_MINUS: i64 = 27;
    pub const KEY_EQUAL: i64 = 24;
    pub const KEY_LEFT_BRACKET: i64 = 33;
    pub const KEY_RIGHT_BRACKET: i64 = 30;
    pub const KEY_BACKSLASH: i64 = 42;
    pub const KEY_SEMICOLON: i64 = 41;
    pub const KEY_QUOTE: i64 = 39;
    pub const KEY_COMMA: i64 = 43;
    pub const KEY_PERIOD: i64 = 47;
    pub const KEY_SLASH: i64 = 44;
    pub const KEY_GRAVE: i64 = 50;

    // 防抖时间（毫秒）
    pub const DEBOUNCE_MS: u64 = 50;

    // 最小录音时长（毫秒）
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

/// PTT 热键配置
static PTT_CONFIG: RwLock<Option<HotkeyConfig>> = RwLock::new(None);

/// 免提热键配置
static HANDS_FREE_CONFIG: RwLock<Option<HotkeyConfig>> = RwLock::new(None);

/// 当前激活的模式
static CURRENT_MODE: RwLock<HotkeyMode> = RwLock::new(HotkeyMode::None);

/// 热键激活时间戳
static HOTKEY_ACTIVE_TIMESTAMP: AtomicU64 = AtomicU64::new(0);

/// 上次按键时间（防抖）
static LAST_KEY_TIME: AtomicU64 = AtomicU64::new(0);

/// 是否处于录制模式
static IS_RECORDING_MODE: AtomicBool = AtomicBool::new(false);

/// AppHandle 指针（用于在 C 回调中发送事件）
static mut APP_HANDLE_PTR: *const () = std::ptr::null();

/// 录制模式下按下的修饰键（使用 Option 包装因为 HashSet::new() 不是 const）
static RECORDING_MODIFIERS: RwLock<Option<HashSet<ModifierKey>>> = RwLock::new(None);

/// 录制模式下按下的常规键
static RECORDING_KEY: RwLock<Option<RegularKey>> = RwLock::new(None);

/// 当前按下的修饰键（支持区分左右）
static PRESSED_MODIFIERS: RwLock<Option<HashSet<ModifierKey>>> = RwLock::new(None);

// ===== 公共 API =====

/// 更新热键配置
pub fn update_hotkey_config(ptt_config: HotkeyConfig, hands_free_config: Option<HotkeyConfig>) {
    log::info!(
        "[CGEventTap] 更新热键配置: PTT={:?}, HandsFree={:?}",
        ptt_config,
        hands_free_config
    );
    if let Ok(mut guard) = PTT_CONFIG.write() {
        *guard = Some(ptt_config);
    }
    if let Ok(mut guard) = HANDS_FREE_CONFIG.write() {
        *guard = hands_free_config;
    }
}

/// 获取 PTT 热键配置
pub fn get_hotkey_config() -> HotkeyConfig {
    PTT_CONFIG
        .read()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_default()
}

/// 获取免提热键配置
pub fn get_hands_free_config() -> Option<HotkeyConfig> {
    HANDS_FREE_CONFIG.read().ok().and_then(|guard| guard.clone())
}

/// 获取当前模式
pub fn get_current_mode() -> HotkeyMode {
    CURRENT_MODE
        .read()
        .ok()
        .map(|m| *m)
        .unwrap_or(HotkeyMode::None)
}

/// 重置当前模式（从 UI 取消/确认录音时调用）
pub fn reset_current_mode() {
    log::info!("[CGEventTap] 重置热键模式");
    set_current_mode(HotkeyMode::None);
}

/// 开始录制模式
pub fn start_recording_mode(app_handle: AppHandle) {
    log::info!("[CGEventTap] 开始热键录制模式");

    // 初始化录制状态
    if let Ok(mut guard) = RECORDING_MODIFIERS.write() {
        *guard = Some(HashSet::new());
    }
    if let Ok(mut guard) = RECORDING_KEY.write() {
        *guard = None;
    }

    IS_RECORDING_MODE.store(true, Ordering::SeqCst);

    let _ = app_handle;
}

/// 停止录制模式
pub fn stop_recording_mode() {
    log::info!("[CGEventTap] 停止热键录制模式");
    IS_RECORDING_MODE.store(false, Ordering::SeqCst);

    if let Ok(mut guard) = RECORDING_MODIFIERS.write() {
        *guard = None;
    }
    if let Ok(mut guard) = RECORDING_KEY.write() {
        *guard = None;
    }
}

/// 检查是否处于录制模式
pub fn is_recording_mode() -> bool {
    IS_RECORDING_MODE.load(Ordering::SeqCst)
}

/// 注册热键监听器（使用 CGEventTap）
pub fn register_hotkeys(app_handle: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    log::info!("[CGEventTap] 注册全局热键监听器...");

    if let Ok(mut guard) = PRESSED_MODIFIERS.write() {
        *guard = Some(HashSet::new());
    }

    // 存储 AppHandle 指针
    unsafe {
        let app_ptr = Box::into_raw(Box::new(app_handle.clone()));
        APP_HANDLE_PTR = app_ptr as *const ();
    }

    // 在新线程中创建 CGEventTap
    thread::Builder::new()
        .name("CGEventTap-Hotkey".to_string())
        .stack_size(4 * 1024 * 1024) // 4MB 栈
        .spawn(move || unsafe {
            // 等待应用完全启动
            thread::sleep(std::time::Duration::from_millis(100));

            log::info!("[CGEventTap] 启动事件监听线程");

            // 创建事件掩码：监听 KeyDown、KeyUp 和修饰键变化
            let event_mask: u64 = (1 << consts::CG_EVENT_KEY_DOWN)
                | (1 << consts::CG_EVENT_KEY_UP)
                | (1 << consts::CG_EVENT_FLAGS_CHANGED);

            // 创建 CGEventTap
            let tap = CGEventTapCreate(
                consts::CG_HID_EVENT_TAP,
                consts::CG_HEAD_INSERT_EVENT_TAP,
                consts::CG_EVENT_TAP_OPTION_DEFAULT,
                event_mask,
                event_callback,
                std::ptr::null_mut(),
            );

            if tap.is_null() {
                log::error!("[CGEventTap] 创建失败！请检查输入监控权限");
                log::error!("  系统偏好设置 → 隐私与安全性 → 输入监控");
                return;
            }

            log::info!("[CGEventTap] 创建成功");

            // 创建 RunLoop 源
            let run_loop_source = CFMachPortCreateRunLoopSource(std::ptr::null_mut(), tap, 0);
            if run_loop_source.is_null() {
                log::error!("[CGEventTap] 创建 RunLoop 源失败");
                return;
            }

            // 添加到当前 RunLoop
            let run_loop = CFRunLoop::get_current();
            let source = CFRunLoopSource::wrap_under_create_rule(run_loop_source as *mut _);
            run_loop.add_source(&source, kCFRunLoopCommonModes);

            // 启用 EventTap
            CGEventTapEnable(tap, true);

            log::info!("[CGEventTap] 热键监听已启动");

            // 运行 RunLoop（阻塞）
            CFRunLoop::run_current();
        })?;

    log::info!("[CGEventTap] 注册成功");
    Ok(())
}

// ===== C 回调函数 =====

extern "C" fn event_callback(
    _proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    _user_info: *mut c_void,
) -> CGEventRef {
    unsafe {
        let keycode = CGEventGetIntegerValueField(event, consts::CG_KEYBOARD_EVENT_KEYCODE);
        let raw_flags = CGEventGetFlags(event);

        // 提取用户修饰键（忽略内部标志）
        let user_modifiers = raw_flags
            & (consts::CMD_FLAG
                | consts::OPT_FLAG
                | consts::CTRL_FLAG
                | consts::SHIFT_FLAG
                | consts::FN_FLAG);

        // 如果处于录制模式，处理录制逻辑
        if IS_RECORDING_MODE.load(Ordering::SeqCst) {
            return handle_recording_event(event_type, keycode, user_modifiers, event);
        }

        // 正常热键处理
        match event_type {
            consts::CG_EVENT_TAP_DISABLED_BY_TIMEOUT | consts::CG_EVENT_TAP_DISABLED_BY_USER_INPUT => {
                log::warn!("[CGEventTap] EventTap 被系统临时禁用，尝试重新启用");
                reenable_event_tap(_proxy);
                event
            }
            consts::CG_EVENT_KEY_DOWN => handle_key_down(keycode, user_modifiers, event),
            consts::CG_EVENT_KEY_UP => handle_key_up(keycode, user_modifiers, event),
            consts::CG_EVENT_FLAGS_CHANGED => handle_flags_changed(user_modifiers, event),
            _ => event,
        }
    }
}

/// 处理录制模式下的事件
unsafe fn handle_recording_event(
    event_type: u32,
    keycode: i64,
    _flags: u64,
    event: CGEventRef,
) -> CGEventRef {
    match event_type {
        consts::CG_EVENT_KEY_DOWN => {
            // 尝试识别常规键
            if let Some(regular_key) = keycode_to_regular_key(keycode) {
                let current_modifiers = get_recording_modifiers();
                // 如果有修饰键，完成录制
                if !current_modifiers.is_empty() {
                    emit_recording_complete(current_modifiers, Some(regular_key));
                }
            }
            // 消费事件，防止传递到其他应用
            std::ptr::null_mut()
        }
        consts::CG_EVENT_KEY_UP => {
            // KeyUp 时不做特殊处理
            std::ptr::null_mut()
        }
        consts::CG_EVENT_FLAGS_CHANGED => {
            let previous_modifiers = get_recording_modifiers();
            let current_modifiers = toggle_modifier_in_set(&RECORDING_MODIFIERS, keycode);

            // 发送录制更新事件
            emit_recording_update(&current_modifiers);

            // 如果所有修饰键都松开了，且之前有修饰键，完成录制（仅修饰键模式）
            if current_modifiers.is_empty() && !previous_modifiers.is_empty() {
                // 使用之前记录的修饰键
                emit_recording_complete(previous_modifiers, None);
            }

            // 消费事件
            std::ptr::null_mut()
        }
        _ => event,
    }
}

/// 处理按键按下
unsafe fn handle_key_down(keycode: i64, flags: u64, event: CGEventRef) -> CGEventRef {
    let now = now_ms();
    let last = LAST_KEY_TIME.load(Ordering::SeqCst);

    // 防抖
    if now - last < consts::DEBOUNCE_MS {
        return event;
    }

    let current_mode = get_current_mode();

    match current_mode {
        HotkeyMode::None => {
            // 检查是否匹配 PTT 热键
            if check_hotkey_match(&get_hotkey_config(), keycode, flags) {
                LAST_KEY_TIME.store(now, Ordering::SeqCst);
                HOTKEY_ACTIVE_TIMESTAMP.store(now, Ordering::SeqCst);
                set_current_mode(HotkeyMode::Ptt);

                log::info!("[CGEventTap] PTT 热键按下 - 开始录音");
                emit_event("hotkey:pressed", HotkeyMode::Ptt);

                // 消费事件，阻止按键传递
                return std::ptr::null_mut();
            }

            // 检查是否匹配免提热键
            if let Some(hf_config) = get_hands_free_config() {
                if check_hotkey_match(&hf_config, keycode, flags) {
                    LAST_KEY_TIME.store(now, Ordering::SeqCst);
                    HOTKEY_ACTIVE_TIMESTAMP.store(now, Ordering::SeqCst);
                    set_current_mode(HotkeyMode::HandsFree);

                    log::info!("[CGEventTap] 免提热键按下 - 开始录音");
                    emit_event("hotkey:pressed", HotkeyMode::HandsFree);

                    return std::ptr::null_mut();
                }
            }
        }
        HotkeyMode::HandsFree => {
            // 在免提模式下，检测到 PTT 或免提热键 → 停止录音
            let should_stop = check_hotkey_match(&get_hotkey_config(), keycode, flags)
                || get_hands_free_config()
                    .map(|hf| {
                        check_hotkey_match(&hf, keycode, flags)
                            && now - HOTKEY_ACTIVE_TIMESTAMP.load(Ordering::SeqCst) > 500
                    })
                    .unwrap_or(false);

            if should_stop {
                let duration = now - HOTKEY_ACTIVE_TIMESTAMP.load(Ordering::SeqCst);
                if duration >= consts::MIN_RECORDING_MS {
                    log::info!("[CGEventTap] 免提模式停止 - 时长 {}ms", duration);
                    emit_event("hotkey:released", ());
                } else {
                    log::debug!("[CGEventTap] 录音时长太短 ({}ms)，取消", duration);
                    emit_event("hotkey:cancelled", ());
                }
                set_current_mode(HotkeyMode::None);
                return std::ptr::null_mut();
            }
        }
        HotkeyMode::Ptt => {
            // PTT 模式下忽略其他按键（但如果是热键的一部分，消费它）
            if check_hotkey_match(&get_hotkey_config(), keycode, flags) {
                return std::ptr::null_mut();
            }
        }
    }

    event
}

/// 处理按键松开
unsafe fn handle_key_up(keycode: i64, flags: u64, event: CGEventRef) -> CGEventRef {
    let current_mode = get_current_mode();

    // 只有 PTT 模式需要在松开时停止
    if current_mode == HotkeyMode::Ptt {
        // 检查热键是否仍然被按住
        let config = get_hotkey_config();

        // 如果松开的是热键中的常规键，或者修饰键不再匹配，则停止
        let key_released = config
            .key
            .map(|k| regular_key_to_keycode(k) == keycode)
            .unwrap_or(false);
        let modifiers_match = check_modifiers_match(&config, flags);

        if key_released || !modifiers_match {
            let now = now_ms();
            let duration = now - HOTKEY_ACTIVE_TIMESTAMP.load(Ordering::SeqCst);

            if duration >= consts::MIN_RECORDING_MS {
                log::info!("[CGEventTap] PTT 热键松开 - 停止录音 (时长 {}ms)", duration);
                emit_event("hotkey:released", ());
            } else {
                log::debug!("[CGEventTap] 录音时长太短 ({}ms)，取消", duration);
                emit_event("hotkey:cancelled", ());
            }

            set_current_mode(HotkeyMode::None);
            return std::ptr::null_mut();
        }
    }

    event
}

/// 处理修饰键变化（用于仅修饰键的热键）
unsafe fn handle_flags_changed(_flags: u64, event: CGEventRef) -> CGEventRef {
    let keycode = CGEventGetIntegerValueField(event, consts::CG_KEYBOARD_EVENT_KEYCODE);
    let pressed_modifiers = toggle_modifier_in_set(&PRESSED_MODIFIERS, keycode);
    let current_mode = get_current_mode();

    match current_mode {
        HotkeyMode::None => {
            // 检查是否匹配仅修饰键的热键
            let ptt_config = get_hotkey_config();
            if ptt_config.key.is_none() && pressed_modifiers_match(&ptt_config, &pressed_modifiers) {
                let now = now_ms();
                let last = LAST_KEY_TIME.load(Ordering::SeqCst);

                if now - last >= consts::DEBOUNCE_MS {
                    LAST_KEY_TIME.store(now, Ordering::SeqCst);
                    HOTKEY_ACTIVE_TIMESTAMP.store(now, Ordering::SeqCst);
                    set_current_mode(HotkeyMode::Ptt);

                    log::info!("[CGEventTap] PTT 修饰键按下 - 开始录音");
                    emit_event("hotkey:pressed", HotkeyMode::Ptt);

                    return std::ptr::null_mut();
                }
            }

            // 检查免提热键
            if let Some(hf_config) = get_hands_free_config() {
                if hf_config.key.is_none() && pressed_modifiers_match(&hf_config, &pressed_modifiers) {
                    let now = now_ms();
                    let last = LAST_KEY_TIME.load(Ordering::SeqCst);

                    if now - last >= consts::DEBOUNCE_MS {
                        LAST_KEY_TIME.store(now, Ordering::SeqCst);
                        HOTKEY_ACTIVE_TIMESTAMP.store(now, Ordering::SeqCst);
                        set_current_mode(HotkeyMode::HandsFree);

                        log::info!("[CGEventTap] 免提修饰键按下 - 开始录音");
                        emit_event("hotkey:pressed", HotkeyMode::HandsFree);

                        return std::ptr::null_mut();
                    }
                }
            }
        }
        HotkeyMode::Ptt => {
            // PTT 模式下，检查修饰键是否松开
            let config = get_hotkey_config();
            if config.key.is_none() && !pressed_modifiers_match(&config, &pressed_modifiers) {
                let now = now_ms();
                let duration = now - HOTKEY_ACTIVE_TIMESTAMP.load(Ordering::SeqCst);

                if duration >= consts::MIN_RECORDING_MS {
                    log::info!(
                        "[CGEventTap] PTT 修饰键松开 - 停止录音 (时长 {}ms)",
                        duration
                    );
                    emit_event("hotkey:released", ());
                } else {
                    log::debug!("[CGEventTap] 录音时长太短 ({}ms)，取消", duration);
                    emit_event("hotkey:cancelled", ());
                }

                set_current_mode(HotkeyMode::None);
                return std::ptr::null_mut();
            }
        }
        HotkeyMode::HandsFree => {
            // 免提模式不需要在修饰键变化时做什么
        }
    }

    event
}

// ===== 辅助函数 =====

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn set_current_mode(mode: HotkeyMode) {
    if let Ok(mut guard) = CURRENT_MODE.write() {
        *guard = mode;
    }
}

/// 检查热键是否匹配
fn check_hotkey_match(config: &HotkeyConfig, keycode: i64, flags: u64) -> bool {
    // 检查修饰键
    if !check_modifiers_match(config, flags) {
        return false;
    }

    // 检查常规键
    match &config.key {
        Some(key) => regular_key_to_keycode(*key) == keycode,
        None => true, // 仅修饰键模式
    }
}

/// 检查修饰键是否匹配
fn check_modifiers_match(config: &HotkeyConfig, flags: u64) -> bool {
    let _ = flags;
    let current_set = PRESSED_MODIFIERS
        .read()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_default();

    pressed_modifiers_match(config, &current_set)
}

unsafe fn reenable_event_tap(proxy: CGEventTapProxy) {
    if !proxy.is_null() {
        CGEventTapEnable(proxy as CFMachPortRef, true);
    }
}

/// 发送事件到前端
fn emit_event<T: serde::Serialize + Clone>(event_name: &str, payload: T) {
    unsafe {
        if !APP_HANDLE_PTR.is_null() {
            let app_handle = &*(APP_HANDLE_PTR as *const AppHandle);
            if let Err(e) = app_handle.emit(event_name, payload) {
                log::error!("[CGEventTap] 发送事件 {} 失败: {}", event_name, e);
            }
        }
    }
}

/// 发送录制更新事件
fn emit_recording_update(modifiers: &HashSet<ModifierKey>) {
    let config = HotkeyConfig {
        modifiers: modifiers.iter().cloned().collect(),
        key: None,
    };
    emit_event("hotkey:recording_update", config);
}

fn pressed_modifiers_match(config: &HotkeyConfig, current_set: &HashSet<ModifierKey>) -> bool {
    let config_set: HashSet<ModifierKey> = config.modifiers.iter().cloned().collect();
    config_set == *current_set
}

fn toggle_modifier_in_set(
    state: &RwLock<Option<HashSet<ModifierKey>>>,
    keycode: i64,
) -> HashSet<ModifierKey> {
    let Some(modifier) = modifier_from_keycode(keycode) else {
        return state
            .read()
            .ok()
            .and_then(|guard| guard.clone())
            .unwrap_or_default();
    };

    if let Ok(mut guard) = state.write() {
        let set = guard.get_or_insert_with(HashSet::new);
        if set.contains(&modifier) {
            set.remove(&modifier);
        } else {
            set.insert(modifier);
        }
        return set.clone();
    }

    HashSet::new()
}

fn get_recording_modifiers() -> HashSet<ModifierKey> {
    RECORDING_MODIFIERS
        .read()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_default()
}

fn modifier_from_keycode(keycode: i64) -> Option<ModifierKey> {
    match keycode {
        consts::KEY_CMD_LEFT => Some(ModifierKey::MetaLeft),
        consts::KEY_CMD_RIGHT => Some(ModifierKey::MetaRight),
        consts::KEY_OPTION_LEFT => Some(ModifierKey::AltLeft),
        consts::KEY_OPTION_RIGHT => Some(ModifierKey::AltRight),
        consts::KEY_CONTROL_LEFT => Some(ModifierKey::ControlLeft),
        consts::KEY_CONTROL_RIGHT => Some(ModifierKey::ControlRight),
        consts::KEY_SHIFT_LEFT => Some(ModifierKey::ShiftLeft),
        consts::KEY_SHIFT_RIGHT => Some(ModifierKey::ShiftRight),
        consts::KEY_FN => Some(ModifierKey::Fn),
        _ => None,
    }
}

/// 发送录制完成事件
fn emit_recording_complete(modifiers: HashSet<ModifierKey>, key: Option<RegularKey>) {
    let config = HotkeyConfig {
        modifiers: modifiers.into_iter().collect(),
        key,
    };
    log::info!("[CGEventTap] 热键录制完成: {:?}", config);
    emit_event("hotkey:recording_complete", config);

    // 自动停止录制模式
    stop_recording_mode();
}

/// 将 RegularKey 转换为 macOS keycode
fn regular_key_to_keycode(key: RegularKey) -> i64 {
    match key {
        RegularKey::KeyA => consts::KEY_A,
        RegularKey::KeyB => consts::KEY_B,
        RegularKey::KeyC => consts::KEY_C,
        RegularKey::KeyD => consts::KEY_D,
        RegularKey::KeyE => consts::KEY_E,
        RegularKey::KeyF => consts::KEY_F,
        RegularKey::KeyG => consts::KEY_G,
        RegularKey::KeyH => consts::KEY_H,
        RegularKey::KeyI => consts::KEY_I,
        RegularKey::KeyJ => consts::KEY_J,
        RegularKey::KeyK => consts::KEY_K,
        RegularKey::KeyL => consts::KEY_L,
        RegularKey::KeyM => consts::KEY_M,
        RegularKey::KeyN => consts::KEY_N,
        RegularKey::KeyO => consts::KEY_O,
        RegularKey::KeyP => consts::KEY_P,
        RegularKey::KeyQ => consts::KEY_Q,
        RegularKey::KeyR => consts::KEY_R,
        RegularKey::KeyS => consts::KEY_S,
        RegularKey::KeyT => consts::KEY_T,
        RegularKey::KeyU => consts::KEY_U,
        RegularKey::KeyV => consts::KEY_V,
        RegularKey::KeyW => consts::KEY_W,
        RegularKey::KeyX => consts::KEY_X,
        RegularKey::KeyY => consts::KEY_Y,
        RegularKey::KeyZ => consts::KEY_Z,
        RegularKey::Num0 => consts::KEY_0,
        RegularKey::Num1 => consts::KEY_1,
        RegularKey::Num2 => consts::KEY_2,
        RegularKey::Num3 => consts::KEY_3,
        RegularKey::Num4 => consts::KEY_4,
        RegularKey::Num5 => consts::KEY_5,
        RegularKey::Num6 => consts::KEY_6,
        RegularKey::Num7 => consts::KEY_7,
        RegularKey::Num8 => consts::KEY_8,
        RegularKey::Num9 => consts::KEY_9,
        RegularKey::F1 => consts::KEY_F1,
        RegularKey::F2 => consts::KEY_F2,
        RegularKey::F3 => consts::KEY_F3,
        RegularKey::F4 => consts::KEY_F4,
        RegularKey::F5 => consts::KEY_F5,
        RegularKey::F6 => consts::KEY_F6,
        RegularKey::F7 => consts::KEY_F7,
        RegularKey::F8 => consts::KEY_F8,
        RegularKey::F9 => consts::KEY_F9,
        RegularKey::F10 => consts::KEY_F10,
        RegularKey::F11 => consts::KEY_F11,
        RegularKey::F12 => consts::KEY_F12,
        RegularKey::Space => consts::KEY_SPACE,
        RegularKey::Return => consts::KEY_RETURN,
        RegularKey::Tab => consts::KEY_TAB,
        RegularKey::Escape => consts::KEY_ESCAPE,
        RegularKey::Backspace => consts::KEY_BACKSPACE,
        RegularKey::Delete => consts::KEY_DELETE,
        RegularKey::Up => consts::KEY_UP,
        RegularKey::Down => consts::KEY_DOWN,
        RegularKey::Left => consts::KEY_LEFT,
        RegularKey::Right => consts::KEY_RIGHT,
        RegularKey::Minus => consts::KEY_MINUS,
        RegularKey::Equal => consts::KEY_EQUAL,
        RegularKey::LeftBracket => consts::KEY_LEFT_BRACKET,
        RegularKey::RightBracket => consts::KEY_RIGHT_BRACKET,
        RegularKey::Backslash => consts::KEY_BACKSLASH,
        RegularKey::Semicolon => consts::KEY_SEMICOLON,
        RegularKey::Quote => consts::KEY_QUOTE,
        RegularKey::Comma => consts::KEY_COMMA,
        RegularKey::Period => consts::KEY_PERIOD,
        RegularKey::Slash => consts::KEY_SLASH,
        RegularKey::Grave => consts::KEY_GRAVE,
    }
}

/// 将 macOS keycode 转换为 RegularKey
fn keycode_to_regular_key(keycode: i64) -> Option<RegularKey> {
    match keycode {
        consts::KEY_A => Some(RegularKey::KeyA),
        consts::KEY_B => Some(RegularKey::KeyB),
        consts::KEY_C => Some(RegularKey::KeyC),
        consts::KEY_D => Some(RegularKey::KeyD),
        consts::KEY_E => Some(RegularKey::KeyE),
        consts::KEY_F => Some(RegularKey::KeyF),
        consts::KEY_G => Some(RegularKey::KeyG),
        consts::KEY_H => Some(RegularKey::KeyH),
        consts::KEY_I => Some(RegularKey::KeyI),
        consts::KEY_J => Some(RegularKey::KeyJ),
        consts::KEY_K => Some(RegularKey::KeyK),
        consts::KEY_L => Some(RegularKey::KeyL),
        consts::KEY_M => Some(RegularKey::KeyM),
        consts::KEY_N => Some(RegularKey::KeyN),
        consts::KEY_O => Some(RegularKey::KeyO),
        consts::KEY_P => Some(RegularKey::KeyP),
        consts::KEY_Q => Some(RegularKey::KeyQ),
        consts::KEY_R => Some(RegularKey::KeyR),
        consts::KEY_S => Some(RegularKey::KeyS),
        consts::KEY_T => Some(RegularKey::KeyT),
        consts::KEY_U => Some(RegularKey::KeyU),
        consts::KEY_V => Some(RegularKey::KeyV),
        consts::KEY_W => Some(RegularKey::KeyW),
        consts::KEY_X => Some(RegularKey::KeyX),
        consts::KEY_Y => Some(RegularKey::KeyY),
        consts::KEY_Z => Some(RegularKey::KeyZ),
        consts::KEY_0 => Some(RegularKey::Num0),
        consts::KEY_1 => Some(RegularKey::Num1),
        consts::KEY_2 => Some(RegularKey::Num2),
        consts::KEY_3 => Some(RegularKey::Num3),
        consts::KEY_4 => Some(RegularKey::Num4),
        consts::KEY_5 => Some(RegularKey::Num5),
        consts::KEY_6 => Some(RegularKey::Num6),
        consts::KEY_7 => Some(RegularKey::Num7),
        consts::KEY_8 => Some(RegularKey::Num8),
        consts::KEY_9 => Some(RegularKey::Num9),
        consts::KEY_F1 => Some(RegularKey::F1),
        consts::KEY_F2 => Some(RegularKey::F2),
        consts::KEY_F3 => Some(RegularKey::F3),
        consts::KEY_F4 => Some(RegularKey::F4),
        consts::KEY_F5 => Some(RegularKey::F5),
        consts::KEY_F6 => Some(RegularKey::F6),
        consts::KEY_F7 => Some(RegularKey::F7),
        consts::KEY_F8 => Some(RegularKey::F8),
        consts::KEY_F9 => Some(RegularKey::F9),
        consts::KEY_F10 => Some(RegularKey::F10),
        consts::KEY_F11 => Some(RegularKey::F11),
        consts::KEY_F12 => Some(RegularKey::F12),
        consts::KEY_SPACE => Some(RegularKey::Space),
        consts::KEY_RETURN => Some(RegularKey::Return),
        consts::KEY_TAB => Some(RegularKey::Tab),
        consts::KEY_ESCAPE => Some(RegularKey::Escape),
        consts::KEY_BACKSPACE => Some(RegularKey::Backspace),
        consts::KEY_DELETE => Some(RegularKey::Delete),
        consts::KEY_UP => Some(RegularKey::Up),
        consts::KEY_DOWN => Some(RegularKey::Down),
        consts::KEY_LEFT => Some(RegularKey::Left),
        consts::KEY_RIGHT => Some(RegularKey::Right),
        consts::KEY_MINUS => Some(RegularKey::Minus),
        consts::KEY_EQUAL => Some(RegularKey::Equal),
        consts::KEY_LEFT_BRACKET => Some(RegularKey::LeftBracket),
        consts::KEY_RIGHT_BRACKET => Some(RegularKey::RightBracket),
        consts::KEY_BACKSLASH => Some(RegularKey::Backslash),
        consts::KEY_SEMICOLON => Some(RegularKey::Semicolon),
        consts::KEY_QUOTE => Some(RegularKey::Quote),
        consts::KEY_COMMA => Some(RegularKey::Comma),
        consts::KEY_PERIOD => Some(RegularKey::Period),
        consts::KEY_SLASH => Some(RegularKey::Slash),
        consts::KEY_GRAVE => Some(RegularKey::Grave),
        _ => None,
    }
}
