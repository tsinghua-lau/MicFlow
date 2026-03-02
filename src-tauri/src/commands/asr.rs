// ASR 相关命令 - 供前端 invoke 调用

use crate::services::asr::volcengine::{ConnectionTestResult, VolcengineClient};
use crate::services::push_to_talk::PushToTalkOrchestrator;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::State;
use tokio::sync::Mutex;

/// 全局 PushToTalk 编排器类型
type OrchestratorState = Arc<Mutex<Option<PushToTalkOrchestrator>>>;

/// ASR 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsrConfig {
    pub app_id: String,
    pub access_token: String,
    pub resource_id: String,
}

/// ASR 状态
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AsrStatus {
    Idle,
    Connecting,
    Listening,
    Processing,
    Done,
    Error,
}

impl Default for AsrStatus {
    fn default() -> Self {
        Self::Idle
    }
}

/// ASR 结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsrResult {
    #[serde(rename = "type")]
    pub result_type: String, // "interim" | "final"
    pub text: String,
    #[serde(rename = "isFinal")]
    pub is_final: bool,
}

/// 启动 ASR 会话（手动控制，通常由热键触发）
#[tauri::command]
pub async fn start_asr(
    orchestrator_state: State<'_, OrchestratorState>,
) -> Result<(), String> {
    log::info!("命令: start_asr");

    let guard = orchestrator_state.lock().await;
    if let Some(ref orchestrator) = *guard {
        orchestrator.start().await
    } else {
        Err("PushToTalk 编排器未初始化".to_string())
    }
}

/// 停止 ASR 会话（手动控制，通常由热键触发）
#[tauri::command]
pub async fn stop_asr(
    orchestrator_state: State<'_, OrchestratorState>,
) -> Result<(), String> {
    log::info!("命令: stop_asr");

    let guard = orchestrator_state.lock().await;
    if let Some(ref orchestrator) = *guard {
        orchestrator.stop().await
    } else {
        Err("PushToTalk 编排器未初始化".to_string())
    }
}

/// 发送音频数据（供前端 Web Audio API 使用）
#[tauri::command]
pub async fn send_audio(
    audio_data: Vec<u8>,
    orchestrator_state: State<'_, OrchestratorState>,
) -> Result<(), String> {
    let guard = orchestrator_state.lock().await;
    if let Some(ref orchestrator) = *guard {
        let asr_service = orchestrator.asr_service();
        let asr = asr_service.lock().await;
        asr.send_audio_bytes(&audio_data).await
    } else {
        Err("PushToTalk 编排器未初始化".to_string())
    }
}

/// 获取当前 ASR 状态
#[tauri::command]
pub fn get_asr_status(state: State<'_, AppState>) -> AsrStatus {
    state.get_asr_status()
}

/// 获取 ASR 配置
#[tauri::command]
pub fn get_asr_config(state: State<'_, AppState>) -> Option<AsrConfig> {
    state.get_asr_config()
}

/// 设置 ASR 配置
#[tauri::command]
pub async fn set_asr_config(
    config: AsrConfig,
    state: State<'_, AppState>,
    orchestrator_state: State<'_, OrchestratorState>,
) -> Result<(), String> {
    log::info!("命令: set_asr_config, app_id={}", config.app_id);

    // 保存到 AppState
    state.set_asr_config(config.clone());

    // 同步到编排器
    let guard = orchestrator_state.lock().await;
    if let Some(ref orchestrator) = *guard {
        orchestrator.set_asr_config(config).await;
    }

    Ok(())
}

/// 测试 ASR 连通性
#[tauri::command]
pub async fn test_asr_connection(
    app_id: String,
    access_token: String,
    resource_id: String,
) -> Result<ConnectionTestResult, String> {
    log::info!("命令: test_asr_connection");
    Ok(VolcengineClient::test_connection(app_id, access_token, resource_id).await)
}
