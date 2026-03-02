// 音频录制器 - 使用 cpal 采集 PCM 音频数据
// 注意：cpal::Stream 不是 Send，所以我们需要在单独的线程中管理它

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use tokio::sync::mpsc;

/// PCM 音频格式配置（匹配火山引擎 ASR 要求）
pub const SAMPLE_RATE: u32 = 16000;
pub const CHANNELS: u16 = 1;
pub const BITS_PER_SAMPLE: u16 = 16;

/// 音频录制器
/// 使用 cpal 在独立线程中采集音频，通过 channel 发送 PCM 数据
pub struct AudioRecorder {
    is_recording: Arc<AtomicBool>,
    stop_signal: Option<mpsc::UnboundedSender<()>>,
}

impl AudioRecorder {
    pub fn new() -> Self {
        Self {
            is_recording: Arc::new(AtomicBool::new(false)),
            stop_signal: None,
        }
    }

    /// 开始录音，返回一个接收 PCM 音频块的 channel
    pub fn start(&mut self) -> Result<mpsc::UnboundedReceiver<Vec<i16>>, String> {
        // 如果已在录音，先停止
        if self.is_recording.load(Ordering::SeqCst) {
            self.stop();
        }

        let (audio_tx, audio_rx) = mpsc::unbounded_channel::<Vec<i16>>();
        let (stop_tx, mut stop_rx) = mpsc::unbounded_channel::<()>();

        let is_recording = self.is_recording.clone();
        is_recording.store(true, Ordering::SeqCst);

        self.stop_signal = Some(stop_tx);

        // 在独立线程中运行 cpal 音频流
        thread::spawn(move || {
            if let Err(e) = run_audio_capture(audio_tx, is_recording.clone(), &mut stop_rx) {
                log::error!("音频采集错误: {}", e);
            }
            is_recording.store(false, Ordering::SeqCst);
            log::debug!("音频采集线程结束");
        });

        log::info!("录音已开始 ({}Hz, {}ch, {}bit)", SAMPLE_RATE, CHANNELS, BITS_PER_SAMPLE);
        Ok(audio_rx)
    }

    /// 停止录音
    pub fn stop(&mut self) {
        if !self.is_recording.load(Ordering::SeqCst) {
            return;
        }

        self.is_recording.store(false, Ordering::SeqCst);

        // 发送停止信号
        if let Some(ref tx) = self.stop_signal {
            let _ = tx.send(());
        }
        self.stop_signal = None;

        log::info!("录音已停止");
    }

    /// 是否正在录音
    pub fn is_recording(&self) -> bool {
        self.is_recording.load(Ordering::SeqCst)
    }
}

impl Default for AudioRecorder {
    fn default() -> Self {
        Self::new()
    }
}

/// 线性插值重采样：将 src_rate 的单声道 f32 音频重采样为 dst_rate 的 i16 PCM
fn resample_mono_f32_to_i16(data: &[f32], src_rate: u32, dst_rate: u32) -> Vec<i16> {
    if src_rate == dst_rate {
        return data
            .iter()
            .map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect();
    }

    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = (data.len() as f64 / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);

    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos as usize;
        let frac = src_pos - idx as f64;

        let sample = if idx + 1 < data.len() {
            data[idx] as f64 * (1.0 - frac) + data[idx + 1] as f64 * frac
        } else {
            data[idx] as f64
        };

        out.push((sample.clamp(-1.0, 1.0) * 32767.0) as i16);
    }
    out
}

/// 将多声道 f32 音频混合为单声道
fn mix_to_mono(data: &[f32], channels: u16) -> Vec<f32> {
    if channels == 1 {
        return data.to_vec();
    }
    let ch = channels as usize;
    data.chunks_exact(ch)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// 在当前线程中运行音频采集
fn run_audio_capture(
    audio_tx: mpsc::UnboundedSender<Vec<i16>>,
    is_recording: Arc<AtomicBool>,
    stop_rx: &mut mpsc::UnboundedReceiver<()>,
) -> Result<(), String> {
    // 获取默认音频输入设备
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or("未找到麦克风设备")?;

    log::info!("使用音频设备: {}", device.name().unwrap_or_default());

    // 获取设备默认输入配置（而非强制指定 16kHz）
    let default_config = device
        .default_input_config()
        .map_err(|e| format!("获取默认音频配置失败: {}", e))?;

    let device_sample_rate = default_config.sample_rate().0;
    let device_channels = default_config.channels();

    log::info!(
        "设备原生配置: {}Hz, {}ch, {:?} → 重采样到 {}Hz, {}ch",
        device_sample_rate,
        device_channels,
        default_config.sample_format(),
        SAMPLE_RATE,
        CHANNELS
    );

    let config = cpal::StreamConfig {
        channels: device_channels,
        sample_rate: cpal::SampleRate(device_sample_rate),
        buffer_size: cpal::BufferSize::Default,
    };

    let recording_flag = is_recording.clone();
    let tx = audio_tx.clone();
    let src_rate = device_sample_rate;
    let src_channels = device_channels;

    // 创建音频输入流（使用设备原生配置）
    let stream = device
        .build_input_stream(
            &config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                if !recording_flag.load(Ordering::SeqCst) {
                    return;
                }

                // 调试：检查原始音频数据
                let _raw_max = data.iter().map(|s| s.abs()).fold(0.0f32, f32::max);

                // 1. 多声道混合为单声道
                let mono = mix_to_mono(data, src_channels);
                // 2. 重采样为目标采样率并转为 i16
                let pcm_data = resample_mono_f32_to_i16(&mono, src_rate, SAMPLE_RATE);

                if !pcm_data.is_empty() {
                    // 调试：每10帧输出一次
                    static FRAME_COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    let count = FRAME_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if count % 10 == 0 {
                        let _pcm_max = pcm_data.iter().map(|s| s.abs()).max().unwrap_or(0);
                        // log::debug!("录音帧 {}: raw_max={:.4}, pcm_max={}, samples={}", count, raw_max, pcm_max, pcm_data.len());
                    }

                    let _ = tx.send(pcm_data);
                }
            },
            |err| {
                log::error!("音频流错误: {}", err);
            },
            None,
        )
        .map_err(|e| format!("创建音频流失败: {}", e))?;

    stream.play().map_err(|e| format!("启动音频流失败: {}", e))?;

    // 等待停止信号或录音标志变为 false
    loop {
        match stop_rx.try_recv() {
            Ok(()) => {
                log::debug!("收到停止信号");
                break;
            }
            Err(mpsc::error::TryRecvError::Empty) => {}
            Err(mpsc::error::TryRecvError::Disconnected) => {
                log::debug!("停止信号通道已断开");
                break;
            }
        }

        if !is_recording.load(Ordering::SeqCst) {
            break;
        }

        thread::sleep(std::time::Duration::from_millis(10));
    }

    drop(stream);
    Ok(())
}
