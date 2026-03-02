// ASR 服务 - 管理状态机和火山引擎 WebSocket 连接
// 参考原项目: open-typeless/src/main/services/asr/asr.service.ts

use crate::commands::asr::{AsrConfig, AsrResult, AsrStatus};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, Mutex};

use super::volcengine::VolcengineClient;

/// 等待最终结果的超时时间（毫秒）
const FINAL_RESULT_TIMEOUT_MS: u64 = 10000;

/// ASR 服务 - 负责管理整个语音识别流程
pub struct AsrService {
    app_handle: AppHandle,
    status: Arc<Mutex<AsrStatus>>,
    config: Arc<Mutex<Option<AsrConfig>>>,
    client: Arc<Mutex<Option<VolcengineClient>>>,
    /// 最后收到的结果
    last_result: Arc<Mutex<Option<AsrResult>>>,
}

impl AsrService {
    pub fn new(app_handle: AppHandle) -> Self {
        Self {
            app_handle,
            status: Arc::new(Mutex::new(AsrStatus::Idle)),
            config: Arc::new(Mutex::new(None)),
            client: Arc::new(Mutex::new(None)),
            last_result: Arc::new(Mutex::new(None)),
        }
    }

    /// 设置配置
    pub async fn set_config(&self, config: AsrConfig) {
        log::info!("设置 ASR 配置: app_id={}", config.app_id);
        *self.config.lock().await = Some(config);
    }

    /// 获取配置
    pub async fn get_config(&self) -> Option<AsrConfig> {
        self.config.lock().await.clone()
    }

    /// 获取当前状态
    pub async fn get_status(&self) -> AsrStatus {
        self.status.lock().await.clone()
    }

    /// 开始 ASR 会话
    pub async fn start(&self) -> Result<(), String> {
        log::info!("开始 ASR 会话");

        // 检查是否已在运行
        let current_status = self.get_status().await;
        if current_status != AsrStatus::Idle {
            log::warn!("ASR 会话已在运行: {:?}", current_status);
            return Ok(());
        }

        // 获取配置
        let config = self.config.lock().await.clone()
            .ok_or("ASR 配置未设置，请先设置 VOLCENGINE_APP_ID 和 VOLCENGINE_ACCESS_TOKEN")?;

        // 清空上次结果
        *self.last_result.lock().await = None;

        // 更新状态
        self.set_status(AsrStatus::Connecting).await;

        // 创建火山引擎客户端
        let mut client = VolcengineClient::new(
            config.app_id,
            config.access_token,
            config.resource_id,
        );

        // 创建结果通道
        let (result_tx, mut result_rx) = mpsc::unbounded_channel::<AsrResult>();
        client.set_result_channel(result_tx);

        // 连接 WebSocket
        match client.connect().await {
            Ok(()) => {
                *self.client.lock().await = Some(client);
                self.set_status(AsrStatus::Listening).await;
                log::info!("ASR 会话已开始，等待音频输入");

                // 结果已通过 result_rx 在 volcengine 的 read_responses 任务中实时转发
                // 这里启动一个转发任务，将结果从 result_rx 转发到前端
                let app_handle = self.app_handle.clone();
                let last_result = self.last_result.clone();
                tokio::spawn(async move {
                    while let Some(result) = result_rx.recv().await {
                        // 保存最后结果
                        *last_result.lock().await = Some(result.clone());
                        // 转发到前端
                        let _ = app_handle.emit("asr:result", result);
                    }
                    log::debug!("ASR 结果转发任务结束");
                });

                Ok(())
            }
            Err(e) => {
                self.set_status(AsrStatus::Error).await;
                self.emit_error(&e);
                Err(e)
            }
        }
    }

    /// 发送音频数据
    pub async fn send_audio(&self, pcm_data: &[i16]) -> Result<(), String> {
        let client = self.client.lock().await;
        if let Some(ref client) = *client {
            client.send_audio(pcm_data).await
        } else {
            // 如果客户端未初始化，静默忽略（可能是在初始化过程中）
            Ok(())
        }
    }

    /// 发送音频数据（字节形式，供命令调用）
    pub async fn send_audio_bytes(&self, audio_data: &[u8]) -> Result<(), String> {
        // 将字节转换为 i16 PCM 数据
        if audio_data.len() % 2 != 0 {
            return Err("音频数据长度必须是2的倍数".to_string());
        }

        let pcm_data: Vec<i16> = audio_data
            .chunks_exact(2)
            .map(|chunk| i16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();

        self.send_audio(&pcm_data).await
    }

    /// 停止 ASR 会话并获取最终结果
    pub async fn stop(&self) -> Result<Option<AsrResult>, String> {
        log::info!("停止 ASR 会话");

        // 检查状态
        let current_status = self.get_status().await;
        if current_status == AsrStatus::Idle {
            log::warn!("ASR 会话未在运行");
            return Ok(None);
        }

        // 不再设置 Processing 状态，因为已经实时显示了文字
        // 直接获取最终结果

        let result = {
            let client = self.client.lock().await;
            if let Some(ref client) = *client {
                // 发送结束信号
                client.finish_audio().await?;
                // 等待最终结果
                match client.wait_for_final_result(FINAL_RESULT_TIMEOUT_MS).await {
                    Ok(result) => result,
                    Err(e) => {
                        log::error!("等待最终结果失败: {}", e);
                        // 返回最后收到的结果
                        self.last_result.lock().await.clone()
                    }
                }
            } else {
                self.last_result.lock().await.clone()
            }
        };

        // 关闭客户端
        {
            let mut client = self.client.lock().await;
            if let Some(ref c) = *client {
                c.close().await;
            }
            *client = None;
        }

        // 更新状态
        self.set_status(AsrStatus::Done).await;

        // 注：最终结果已在 read_responses 任务中实时转发到前端，无需再次发送
        // 状态重置延迟：等待窗口隐藏和文本插入完成 (150ms焦点切换 + 100ms粘贴 + 缓冲)
        let status = self.status.clone();
        tokio::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
            *status.lock().await = AsrStatus::Idle;
        });

        log::info!("ASR 会话已结束: result={:?}", result.as_ref().map(|r| &r.text));
        Ok(result)
    }

    /// 取消 ASR 会话（不等待结果）
    pub async fn cancel(&self) {
        log::info!("取消 ASR 会话");

        // 关闭客户端
        {
            let mut client = self.client.lock().await;
            if let Some(ref c) = *client {
                c.close().await;
            }
            *client = None;
        }

        // 重置状态
        self.set_status(AsrStatus::Idle).await;
    }

    /// 设置状态并发送事件到前端
    async fn set_status(&self, status: AsrStatus) {
        log::debug!("ASR 状态变更: {:?}", status);
        *self.status.lock().await = status.clone();
        let _ = self.app_handle.emit("asr:status", status);
    }

    /// 发送错误到前端
    fn emit_error(&self, error: &str) {
        log::error!("ASR 错误: {}", error);
        let _ = self.app_handle.emit("asr:error", error);
    }
}
