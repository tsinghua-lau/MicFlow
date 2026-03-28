// Push-to-Talk 编排器 - 协调热键、录音、ASR、文本输入、浮动窗口
// 参考原项目: open-typeless/src/main/services/push-to-talk/push-to-talk.service.ts

use crate::commands::asr::AsrConfig;
use crate::services::asr::AsrService;
use crate::services::audio::AudioRecorder;
use crate::services::text_input::TextInserter;
use crate::windows::floating;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex as TokioMutex;

/// 配置常量
mod config {
    /// 浮窗显示延迟（毫秒）
    /// 过滤极短按压，避免疯狂点按时弹框频繁闪烁
    pub const FLOATING_WINDOW_SHOW_DELAY_MS: u64 = 120;

    /// 隐藏窗口后等待焦点切换的延迟（毫秒）
    pub const FOCUS_SWITCH_DELAY_MS: u64 = 150;

    /// 是否自动插入文本
    pub const AUTO_INSERT_TEXT: bool = true;

    /// 音频缓冲大小（采样数）- 16kHz 采样率下 100ms = 1600 采样
    pub const AUDIO_BUFFER_SIZE: usize = 1600;

    /// 音量事件发送间隔（毫秒）
    pub const AUDIO_LEVEL_INTERVAL_MS: u64 = 50;
}

/// Push-to-Talk 编排器
/// 负责协调整个语音输入流程：
/// 1. 热键按下 -> 显示浮动窗口 + 开始录音 + 开始 ASR
/// 2. 热键松开 -> 停止录音 + 获取 ASR 结果 + 隐藏窗口 + 插入文本
pub struct PushToTalkOrchestrator {
    app_handle: AppHandle,
    audio_recorder: Arc<StdMutex<AudioRecorder>>,
    asr_service: Arc<TokioMutex<AsrService>>,
    is_active: Arc<AtomicBool>,
    session_token: Arc<AtomicU64>,
}

impl PushToTalkOrchestrator {
    pub fn new(app_handle: AppHandle) -> Result<Self, String> {
        let asr_service = AsrService::new(app_handle.clone());

        Ok(Self {
            app_handle,
            audio_recorder: Arc::new(StdMutex::new(AudioRecorder::new())),
            asr_service: Arc::new(TokioMutex::new(asr_service)),
            is_active: Arc::new(AtomicBool::new(false)),
            session_token: Arc::new(AtomicU64::new(0)),
        })
    }

    /// 设置 ASR 配置
    pub async fn set_asr_config(&self, config: AsrConfig) {
        let asr = self.asr_service.lock().await;
        asr.set_config(config).await;
    }

    /// 获取 ASR 配置
    pub async fn get_asr_config(&self) -> Option<AsrConfig> {
        let asr = self.asr_service.lock().await;
        asr.get_config().await
    }

    /// 检查是否正在进行 push-to-talk
    pub fn is_active(&self) -> bool {
        self.is_active.load(Ordering::SeqCst)
    }

    /// 开始 Push-to-Talk（热键按下时调用）
    pub async fn start(&self) -> Result<(), String> {
        // 防止重复启动
        if self.is_active.swap(true, Ordering::SeqCst) {
            log::warn!("Push-to-Talk 已在进行中");
            return Ok(());
        }

        let session_token = self.session_token.fetch_add(1, Ordering::SeqCst) + 1;

        log::info!("Push-to-Talk 开始 (session={})", session_token);

        // 1. 延迟显示浮动窗口，过滤极短按压带来的闪烁
        let app_handle_for_window = self.app_handle.clone();
        let is_active_for_window = self.is_active.clone();
        let session_token_ref = self.session_token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_millis(
                config::FLOATING_WINDOW_SHOW_DELAY_MS,
            ))
            .await;

            if !is_active_for_window.load(Ordering::SeqCst)
                || session_token_ref.load(Ordering::SeqCst) != session_token
            {
                return;
            }

            if let Err(e) = floating::show_floating_window(&app_handle_for_window) {
                log::error!("显示浮动窗口失败: {}", e);
            }
        });

        // 2. 启动 ASR 服务
        {
            let asr = self.asr_service.lock().await;
            if let Err(e) = asr.start().await {
                self.is_active.store(false, Ordering::SeqCst);
                self.session_token.fetch_add(1, Ordering::SeqCst);
                let _ = floating::hide_floating_window(&self.app_handle);
                return Err(e);
            }
        }

        if !self.is_session_current(session_token) {
            log::warn!(
                "Push-to-Talk 启动流程在 ASR 初始化后已过期，终止后续启动 (session={})",
                session_token
            );
            self.cleanup_stale_session().await;
            return Ok(());
        }

        // 3. 启动录音并创建音频转发任务
        let audio_rx = {
            let mut recorder = self.audio_recorder.lock().map_err(|e| e.to_string())?;
            recorder.start()?
        };

        if !self.is_session_current(session_token) {
            log::warn!(
                "Push-to-Talk 启动流程在录音启动后已过期，回收本次会话 (session={})",
                session_token
            );
            self.cleanup_stale_session().await;
            return Ok(());
        }

        // 4. 启动带缓冲的音频转发任务
        let asr_service = self.asr_service.clone();
        let is_active = self.is_active.clone();
        let session_token_ref = self.session_token.clone();
        let app_handle_for_audio = self.app_handle.clone();
        tokio::spawn(async move {
            let mut rx = audio_rx;
            let mut buffer: Vec<i16> = Vec::with_capacity(config::AUDIO_BUFFER_SIZE * 2);
            let mut last_level_time = std::time::Instant::now();

            while let Some(pcm_data) = rx.recv().await {
                // 检查是否还在活动状态
                if !is_active.load(Ordering::SeqCst)
                    || session_token_ref.load(Ordering::SeqCst) != session_token
                {
                    // 发送剩余缓冲数据
                    if !buffer.is_empty() {
                        let asr = asr_service.lock().await;
                        let _ = asr.send_audio(&buffer).await;
                    }
                    break;
                }

                // 计算并发送音量级别（限制发送频率）
                if last_level_time.elapsed().as_millis() >= config::AUDIO_LEVEL_INTERVAL_MS as u128 {
                    let level = calculate_audio_level(&pcm_data);
                    let _ = app_handle_for_audio.emit("audio:level", level);
                    last_level_time = std::time::Instant::now();
                }

                // 累积到缓冲区
                buffer.extend_from_slice(&pcm_data);

                // 缓冲区达到阈值时发送
                if buffer.len() >= config::AUDIO_BUFFER_SIZE {
                    let asr = asr_service.lock().await;
                    if let Err(e) = asr.send_audio(&buffer).await {
                        log::error!("发送音频数据失败: {}", e);
                        break;
                    }
                    buffer.clear();
                }
            }
            // 发送最后一个音量为0的事件，表示停止
            let _ = app_handle_for_audio.emit("audio:level", 0.0f32);
            log::debug!("音频转发任务结束 (session={})", session_token);
        });

        Ok(())
    }

    /// 停止 Push-to-Talk（热键松开时调用）
    pub async fn stop(&self) -> Result<(), String> {
        // 检查是否在活动状态
        if !self.is_active.swap(false, Ordering::SeqCst) {
            log::warn!("Push-to-Talk 未在进行中");
            return Ok(());
        }

        let session_token = self.session_token.fetch_add(1, Ordering::SeqCst) + 1;
        log::info!("Push-to-Talk 停止 (invalidate_session={})", session_token);

        // 1. 停止录音
        {
            let mut recorder = self.audio_recorder.lock().map_err(|e| e.to_string())?;
            recorder.stop();
        }

        // 2. 立即隐藏浮窗，避免等待最终结果时界面长时间卡住
        let _ = floating::hide_floating_window(&self.app_handle);
        floating::restore_main_window_if_needed(&self.app_handle);

        // 3. 停止 ASR 并获取结果
        let result = {
            let asr = self.asr_service.lock().await;
            asr.stop().await?
        };

        // 4. 如有结果则插入文本
        if config::AUTO_INSERT_TEXT {
            if let Some(result) = result {
                if !result.text.is_empty() {
                    let text = result.text.clone();
                    let app_handle = self.app_handle.clone();

                    // 浮窗已隐藏，这里只需等待焦点稳定后插入文本
                    tokio::task::spawn_blocking(move || {
                        // a. 等待焦点切换回原应用
                        std::thread::sleep(std::time::Duration::from_millis(config::FOCUS_SWITCH_DELAY_MS));

                        // b. 恢复主窗口（焦点已在其他应用，主窗口会在后面）
                        floating::restore_main_window_if_needed(&app_handle);

                        // c. 插入文本
                        match TextInserter::new() {
                            Ok(mut inserter) => {
                                if let Err(e) = inserter.insert_text(&text) {
                                    log::error!("插入文本失败: {}", e);
                                    let _ = app_handle.emit("asr:error", format!("插入文本失败: {}", e));
                                } else {
                                    log::info!("文本已插入: {}", text);
                                }
                            }
                            Err(e) => {
                                log::error!("创建 TextInserter 失败: {}", e);
                            }
                        }
                    });
                }
            }
        }

        Ok(())
    }

    /// 取消 Push-to-Talk（按键时间太短时调用）
    pub async fn cancel(&self) {
        if !self.is_active.swap(false, Ordering::SeqCst) {
            return;
        }

        let session_token = self.session_token.fetch_add(1, Ordering::SeqCst) + 1;
        log::info!("Push-to-Talk 取消 (invalidate_session={})", session_token);

        // 停止录音
        if let Ok(mut recorder) = self.audio_recorder.lock() {
            recorder.stop();
        }

        // 取消 ASR
        {
            let asr = self.asr_service.lock().await;
            asr.cancel().await;
        }

        // 隐藏浮动窗口
        let _ = floating::hide_floating_window(&self.app_handle);
        floating::restore_main_window_if_needed(&self.app_handle);
    }

    /// 获取 ASR 服务引用（供命令使用）
    pub fn asr_service(&self) -> Arc<TokioMutex<AsrService>> {
        self.asr_service.clone()
    }

    /// 获取 AudioRecorder 引用（供命令使用）
    pub fn audio_recorder(&self) -> Arc<StdMutex<AudioRecorder>> {
        self.audio_recorder.clone()
    }

    fn is_session_current(&self, session_token: u64) -> bool {
        self.is_active.load(Ordering::SeqCst)
            && self.session_token.load(Ordering::SeqCst) == session_token
    }

    async fn cleanup_stale_session(&self) {
        self.is_active.store(false, Ordering::SeqCst);

        if let Ok(mut recorder) = self.audio_recorder.lock() {
            recorder.stop();
        }

        {
            let asr = self.asr_service.lock().await;
            asr.cancel().await;
        }

        let _ = floating::hide_floating_window(&self.app_handle);
        floating::restore_main_window_if_needed(&self.app_handle);
    }
}

/// 计算音频级别（0.0 - 1.0）
/// 使用 RMS（均方根）算法，更能反映人耳感知的音量
fn calculate_audio_level(pcm_data: &[i16]) -> f32 {
    if pcm_data.is_empty() {
        return 0.0;
    }

    // 计算 RMS
    let sum_squares: f64 = pcm_data
        .iter()
        .map(|&s| (s as f64) * (s as f64))
        .sum();
    let rms = (sum_squares / pcm_data.len() as f64).sqrt();

    // 归一化到 0.0 - 1.0 范围
    // 使用较低的阈值（2000）来获得更明显的视觉效果
    let normalized = (rms / 2000.0).min(1.0) as f32;

    // 应用更陡峭的曲线，使变化更明显
    // 使用 pow(0.6) 使低音量更容易显示
    normalized.powf(0.6)
}
