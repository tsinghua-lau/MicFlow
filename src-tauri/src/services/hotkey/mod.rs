// 全局热键服务

pub mod config;

// macOS 上使用 CGEventTap 实现事件拦截
#[cfg(target_os = "macos")]
pub mod cgeventtap;

// 其他平台使用 rdev 监听（不消费事件）
#[cfg(not(target_os = "macos"))]
pub mod listener;

pub use config::HotkeyConfig;

// macOS 上导出 CGEventTap 版本的 API
#[cfg(target_os = "macos")]
pub use cgeventtap::{
    get_current_mode, get_hands_free_config, get_hotkey_config, is_recording_mode, register_hotkeys,
    reset_current_mode, start_recording_mode, stop_recording_mode, update_hotkey_config, HotkeyMode,
};

// 其他平台使用 listener 版本
#[cfg(not(target_os = "macos"))]
pub use listener::{
    get_current_mode, get_hands_free_config, get_hotkey_config, is_recording_mode, register_hotkeys,
    reset_current_mode, start_recording_mode, stop_recording_mode, update_hotkey_config, HotkeyMode,
};
