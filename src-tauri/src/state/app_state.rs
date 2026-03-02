// 应用全局状态 - 通过 Tauri 的 .manage() 注册

use crate::commands::asr::{AsrConfig, AsrStatus};
use std::sync::Mutex;

/// 应用全局状态
pub struct AppState {
    /// ASR 状态
    asr_status: Mutex<AsrStatus>,
    /// ASR 配置
    asr_config: Mutex<Option<AsrConfig>>,
    /// 是否正在录音
    is_recording: Mutex<bool>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            asr_status: Mutex::new(AsrStatus::Idle),
            asr_config: Mutex::new(None),
            is_recording: Mutex::new(false),
        }
    }

    // === ASR 状态 ===

    pub fn get_asr_status(&self) -> AsrStatus {
        self.asr_status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    #[allow(dead_code)]
    pub fn set_asr_status(&self, status: AsrStatus) {
        *self.asr_status.lock().unwrap_or_else(|e| e.into_inner()) = status;
    }

    // === ASR 配置 ===

    pub fn get_asr_config(&self) -> Option<AsrConfig> {
        self.asr_config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_asr_config(&self, config: AsrConfig) {
        *self.asr_config.lock().unwrap_or_else(|e| e.into_inner()) = Some(config);
    }

    // === 录音状态 ===

    #[allow(dead_code)]
    pub fn is_recording(&self) -> bool {
        *self.is_recording.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[allow(dead_code)]
    pub fn set_recording(&self, recording: bool) {
        *self.is_recording.lock().unwrap_or_else(|e| e.into_inner()) = recording;
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
