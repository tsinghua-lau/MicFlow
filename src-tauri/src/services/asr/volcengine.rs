// 火山引擎 ASR WebSocket 客户端
// 实现 V3 BigModel 二进制协议
// 参考原 Electron 项目: open-typeless/src/main/services/asr/lib/volcengine-client.ts

use crate::commands::asr::AsrResult;
use bytes::{Buf, BufMut, BytesMut};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use futures_util::{SinkExt, StreamExt};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{
        client::IntoClientRequest,
        http::header::{HeaderName, HeaderValue},
        protocol::Message,
    },
};

/// 火山引擎 WebSocket 地址
// const VOLCENGINE_WSS_URL: &str = "wss://openspeech.bytedance.com/api/v3/sauc/bigmodel";
const VOLCENGINE_WSS_URL: &str = "wss://openspeech.bytedance.com/api/v3/sauc/bigmodel_async";

/// 协议常量
mod protocol {
    pub const VERSION: u8 = 0b0001;
    pub const HEADER_SIZE: u8 = 0b0001;

    pub const MSG_FULL_CLIENT_REQUEST: u8 = 0b0001;
    pub const MSG_AUDIO_ONLY_REQUEST: u8 = 0b0010;
    pub const MSG_FULL_SERVER_RESPONSE: u8 = 0b1001;
    pub const MSG_SERVER_ACK: u8 = 0b1011;
    pub const MSG_SERVER_ERROR: u8 = 0b1111;

    pub const FLAG_POS_SEQUENCE: u8 = 0b0001;
    pub const FLAG_NEG_SEQUENCE: u8 = 0b0011;

    pub const SERIAL_NONE: u8 = 0b0000;
    pub const SERIAL_JSON: u8 = 0b0001;

    pub const COMPRESS_NONE: u8 = 0b0000;
    pub const COMPRESS_GZIP: u8 = 0b0001;
}

/// WebSocket 写端类型
type WsSink = futures_util::stream::SplitSink<
    tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    Message,
>;

/// 解析后的服务器响应
#[derive(Debug)]
pub enum ServerMessage {
    Ack { sequence: i32 },
    Result { text: String, is_final: bool },
    Error { code: i32, message: String },
}

/// 火山引擎 ASR 客户端
pub struct VolcengineClient {
    app_id: String,
    access_token: String,
    resource_id: String,
    request_id: String,
    /// WebSocket 写端
    ws_sink: Arc<Mutex<Option<WsSink>>>,
    /// 序列号
    sequence: AtomicI32,
    /// 是否已关闭
    closed: Arc<AtomicBool>,
    /// 结果回调通道（用于实时转发中间结果）
    result_tx: Option<mpsc::UnboundedSender<AsrResult>>,
    /// 最终结果通道（用于等待最终结果）
    final_result_rx: Arc<Mutex<Option<oneshot::Receiver<AsrResult>>>>,
}

/// 连接测试结果
#[derive(Debug, Clone, serde::Serialize)]
pub struct ConnectionTestResult {
    pub success: bool,
    pub message: String,
    pub latency_ms: Option<u64>,
}

impl VolcengineClient {
    pub fn new(app_id: String, access_token: String, resource_id: String) -> Self {
        Self {
            app_id,
            access_token,
            resource_id,
            request_id: uuid::Uuid::new_v4().to_string(),
            ws_sink: Arc::new(Mutex::new(None)),
            sequence: AtomicI32::new(1),
            closed: Arc::new(AtomicBool::new(false)),
            result_tx: None,
            final_result_rx: Arc::new(Mutex::new(None)),
        }
    }

    /// 测试连接（静态方法，不需要完整的客户端实例）
    pub async fn test_connection(
        app_id: String,
        access_token: String,
        resource_id: String,
    ) -> ConnectionTestResult {
        let start_time = std::time::Instant::now();
        let request_id = uuid::Uuid::new_v4().to_string();

        log::info!("测试火山引擎 ASR 连接: request_id={}", request_id);

        // 构建带认证头的请求
        let request = match VOLCENGINE_WSS_URL.into_client_request() {
            Ok(mut req) => {
                let headers = req.headers_mut();
                headers.insert(
                    HeaderName::from_static("x-api-app-key"),
                    HeaderValue::from_str(&app_id).unwrap(),
                );
                headers.insert(
                    HeaderName::from_static("x-api-access-key"),
                    HeaderValue::from_str(&access_token).unwrap(),
                );
                headers.insert(
                    HeaderName::from_static("x-api-resource-id"),
                    HeaderValue::from_str(&resource_id).unwrap(),
                );
                headers.insert(
                    HeaderName::from_static("x-api-connect-id"),
                    HeaderValue::from_str(&request_id).unwrap(),
                );
                req
            }
            Err(e) => {
                return ConnectionTestResult {
                    success: false,
                    message: format!("构建请求失败: {}", e),
                    latency_ms: None,
                };
            }
        };

        // 尝试连接 WebSocket（设置超时）
        let connect_result = tokio::time::timeout(
            tokio::time::Duration::from_secs(10),
            connect_async_with_config(request, None, false),
        )
        .await;

        let (ws_stream, response) = match connect_result {
            Ok(Ok((stream, resp))) => (stream, resp),
            Ok(Err(e)) => {
                let error_msg = format!("{}", e);
                let message = if error_msg.contains("401") || error_msg.contains("Unauthorized") {
                    "认证失败：请检查 App ID 和 Access Token".to_string()
                } else if error_msg.contains("403") || error_msg.contains("Forbidden") {
                    "访问被拒绝：请检查 Resource ID 或账户权限".to_string()
                } else if error_msg.contains("dns") || error_msg.contains("resolve") {
                    "网络错误：无法解析服务器地址".to_string()
                } else {
                    format!("连接失败: {}", e)
                };
                return ConnectionTestResult {
                    success: false,
                    message,
                    latency_ms: Some(start_time.elapsed().as_millis() as u64),
                };
            }
            Err(_) => {
                return ConnectionTestResult {
                    success: false,
                    message: "连接超时：请检查网络连接".to_string(),
                    latency_ms: Some(start_time.elapsed().as_millis() as u64),
                };
            }
        };

        let status = response.status();
        if !status.is_informational() && status.as_u16() != 101 {
            return ConnectionTestResult {
                success: false,
                message: format!("服务器返回异常状态: {}", status),
                latency_ms: Some(start_time.elapsed().as_millis() as u64),
            };
        }

        // 连接成功，发送初始化请求并等待响应
        let (mut sink, mut stream) = ws_stream.split();

        // 构建并发送初始化请求
        let init_request = serde_json::json!({
            "user": {
                "uid": format!("micflow_test_{}", &request_id[..8])
            },
            "audio": {
                "format": "pcm",
                "sample_rate": 16000,
                "channel": 1,
                "bits": 16,
                "codec": "raw"
            },
            "request": {
                "model_name": "bigmodel",
                "enable_punc": true,
                "enable_itn": true,
                "result_type": "full"
            }
        });

        let payload = match serde_json::to_vec(&init_request) {
            Ok(p) => p,
            Err(e) => {
                return ConnectionTestResult {
                    success: false,
                    message: format!("JSON 序列化失败: {}", e),
                    latency_ms: Some(start_time.elapsed().as_millis() as u64),
                };
            }
        };

        let compressed = match Self::gzip_compress(&payload) {
            Ok(c) => c,
            Err(e) => {
                return ConnectionTestResult {
                    success: false,
                    message: e,
                    latency_ms: Some(start_time.elapsed().as_millis() as u64),
                };
            }
        };

        let message = Self::build_full_client_request(1, &compressed);

        if let Err(e) = sink.send(Message::Binary(message.into())).await {
            return ConnectionTestResult {
                success: false,
                message: format!("发送初始化请求失败: {}", e),
                latency_ms: Some(start_time.elapsed().as_millis() as u64),
            };
        }

        // 等待服务器响应（ACK 或错误）
        let response_result = tokio::time::timeout(
            tokio::time::Duration::from_secs(5),
            stream.next(),
        )
        .await;

        let latency = start_time.elapsed().as_millis() as u64;

        match response_result {
            Ok(Some(Ok(Message::Binary(data)))) => {
                if let Some(server_msg) = Self::parse_response(&data) {
                    match server_msg {
                        ServerMessage::Ack { .. } => {
                            // 关闭连接
                            let _ = sink.close().await;
                            ConnectionTestResult {
                                success: true,
                                message: "连接成功".to_string(),
                                latency_ms: Some(latency),
                            }
                        }
                        ServerMessage::Error { code, message } => {
                            let _ = sink.close().await;
                            ConnectionTestResult {
                                success: false,
                                message: format!("服务器错误 ({}): {}", code, message),
                                latency_ms: Some(latency),
                            }
                        }
                        ServerMessage::Result { .. } => {
                            let _ = sink.close().await;
                            ConnectionTestResult {
                                success: true,
                                message: "连接成功".to_string(),
                                latency_ms: Some(latency),
                            }
                        }
                    }
                } else {
                    let _ = sink.close().await;
                    // 响应无法按协议解析，但连接本身成功
                    if data.len() >= 4 {
                        let msg_type = (data[1] >> 4) & 0x0F;
                        let msg_type_name = match msg_type {
                            protocol::MSG_FULL_SERVER_RESPONSE => "FullServerResponse",
                            protocol::MSG_SERVER_ACK => "ServerAck",
                            protocol::MSG_SERVER_ERROR => "ServerError",
                            _ => "Unknown",
                        };
                        log::warn!("收到无法解析的响应: msg_type=0x{:X}({}), len={}", msg_type, msg_type_name, data.len());
                    }
                    ConnectionTestResult {
                        success: true,
                        message: "连接成功".to_string(),
                        latency_ms: Some(latency),
                    }
                }
            }
            Ok(Some(Ok(Message::Close(reason)))) => {
                ConnectionTestResult {
                    success: false,
                    message: format!("服务器关闭连接: {:?}", reason),
                    latency_ms: Some(latency),
                }
            }
            Ok(Some(Err(e))) => {
                ConnectionTestResult {
                    success: false,
                    message: format!("接收响应失败: {}", e),
                    latency_ms: Some(latency),
                }
            }
            Ok(None) => {
                ConnectionTestResult {
                    success: false,
                    message: "服务器未响应".to_string(),
                    latency_ms: Some(latency),
                }
            }
            Err(_) => {
                ConnectionTestResult {
                    success: false,
                    message: "等待响应超时".to_string(),
                    latency_ms: Some(latency),
                }
            }
            Ok(Some(Ok(Message::Text(text)))) => {
                // 服务器返回了文本响应（可能是 JSON）
                let _ = sink.close().await;
                let preview = if text.len() > 50 {
                    format!("{}...", &text[..50])
                } else {
                    text.clone()
                };
                ConnectionTestResult {
                    success: true,
                    message: format!("连接成功（文本响应: {}）", preview),
                    latency_ms: Some(latency),
                }
            }
            _ => {
                ConnectionTestResult {
                    success: false,
                    message: "收到非预期的响应类型".to_string(),
                    latency_ms: Some(latency),
                }
            }
        }
    }

    /// 设置结果回调通道（用于实时转发中间结果到前端）
    pub fn set_result_channel(&mut self, tx: mpsc::UnboundedSender<AsrResult>) {
        self.result_tx = Some(tx);
    }

    /// 连接 WebSocket 并开始会话
    pub async fn connect(&mut self) -> Result<(), String> {
        log::info!("连接火山引擎 ASR: request_id={}", self.request_id);

        // 构建带认证头的请求
        let mut request = VOLCENGINE_WSS_URL
            .into_client_request()
            .map_err(|e| format!("构建请求失败: {}", e))?;

        let headers = request.headers_mut();
        headers.insert(
            HeaderName::from_static("x-api-app-key"),
            HeaderValue::from_str(&self.app_id).unwrap(),
        );
        headers.insert(
            HeaderName::from_static("x-api-access-key"),
            HeaderValue::from_str(&self.access_token).unwrap(),
        );
        headers.insert(
            HeaderName::from_static("x-api-resource-id"),
            HeaderValue::from_str(&self.resource_id).unwrap(),
        );
        headers.insert(
            HeaderName::from_static("x-api-connect-id"),
            HeaderValue::from_str(&self.request_id).unwrap(),
        );

        // 连接 WebSocket
        let (ws_stream, response) = connect_async_with_config(request, None, false)
            .await
            .map_err(|e| format!("WebSocket 连接失败: {}", e))?;

        log::info!("WebSocket 连接成功: status={}", response.status());

        // 分离读写端
        let (sink, stream) = ws_stream.split();
        *self.ws_sink.lock().await = Some(sink);

        // 创建最终结果通道
        let (final_tx, final_rx) = oneshot::channel::<AsrResult>();
        *self.final_result_rx.lock().await = Some(final_rx);

        // 启动后台读取任务（实时读取响应并转发）
        let result_tx = self.result_tx.clone();
        let closed = self.closed.clone();
        tokio::spawn(async move {
            Self::read_responses(stream, result_tx, final_tx, closed).await;
        });

        // 发送初始化请求
        self.send_full_client_request().await?;

        log::info!("火山引擎 ASR 会话已开始");
        Ok(())
    }

    /// 后台任务：持续读取 WebSocket 响应
    async fn read_responses(
        mut stream: futures_util::stream::SplitStream<
            tokio_tungstenite::WebSocketStream<
                tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
            >,
        >,
        result_tx: Option<mpsc::UnboundedSender<AsrResult>>,
        final_tx: oneshot::Sender<AsrResult>,
        closed: Arc<AtomicBool>,
    ) {
        let mut final_tx = Some(final_tx);
        let mut last_result: Option<AsrResult> = None;

        while !closed.load(Ordering::SeqCst) {
            match stream.next().await {
                Some(Ok(Message::Binary(data))) => {
                    if let Some(server_msg) = Self::parse_response(&data) {
                        match server_msg {
                            ServerMessage::Result { text, is_final } => {
                                let result = AsrResult {
                                    result_type: if is_final { "final" } else { "interim" }.to_string(),
                                    text: text.clone(),
                                    is_final,
                                };

                                // 实时转发到前端
                                if let Some(ref tx) = result_tx {
                                    let _ = tx.send(result.clone());
                                }

                                if is_final {
                                    log::debug!("收到最终结果: {}", text);
                                    // 发送到最终结果通道
                                    if let Some(tx) = final_tx.take() {
                                        let _ = tx.send(result);
                                    }
                                    break;
                                } else {
                                    last_result = Some(result);
                                }
                            }
                            ServerMessage::Ack { sequence } => {
                                log::trace!("收到 ACK: seq={}", sequence);
                            }
                            ServerMessage::Error { code, message } => {
                                log::error!("服务器错误: code={}, msg={}", code, message);
                                break;
                            }
                        }
                    }
                }
                Some(Ok(Message::Close(reason))) => {
                    log::info!("WebSocket 关闭: {:?}", reason);
                    break;
                }
                Some(Err(e)) => {
                    log::error!("WebSocket 读取错误: {}", e);
                    break;
                }
                None => {
                    log::info!("WebSocket 流结束");
                    break;
                }
                _ => {}
            }
        }

        // 如果没有收到最终结果但有中间结果，发送最后一个中间结果作为最终结果
        if let Some(tx) = final_tx {
            if let Some(mut result) = last_result {
                result.is_final = true;
                result.result_type = "final".to_string();
                let _ = tx.send(result);
            }
        }

        log::debug!("WebSocket 读取任务结束");
    }

    /// 发送完整客户端请求（包含配置信息）
    async fn send_full_client_request(&self) -> Result<(), String> {
        let request = serde_json::json!({
            "user": {
                "uid": format!("micflow_{}", &self.request_id[..8])
            },
            "audio": {
                "format": "pcm",
                "sample_rate": 16000,
                "channel": 1,
                "bits": 16,
                "codec": "raw"
            },
            "request": {
                "model_name": "bigmodel",
                "enable_punc": true,
                "enable_itn": true,
                "enable_ddc": true,
                "show_utterances": true,
                "result_type": "full"
            }
        });

        let payload = serde_json::to_vec(&request)
            .map_err(|e| format!("JSON 序列化失败: {}", e))?;

        let compressed = Self::gzip_compress(&payload)?;
        let seq = self.sequence.fetch_add(1, Ordering::SeqCst);
        let message = Self::build_full_client_request(seq, &compressed);

        log::debug!("发送初始化请求: seq={}, payload_size={}", seq, compressed.len());
        self.send_binary(&message).await
    }

    /// 发送音频数据
    pub async fn send_audio(&self, pcm_data: &[i16]) -> Result<(), String> {
        if pcm_data.is_empty() || self.closed.load(Ordering::SeqCst) {
            return Ok(());
        }

        // 调试：检查音频数据是否有效（非静音）
        let max_amplitude = pcm_data.iter().map(|s| s.abs()).max().unwrap_or(0);
        let avg_amplitude: i32 = pcm_data.iter().map(|s| (*s as i32).abs()).sum::<i32>() / pcm_data.len() as i32;
        if self.sequence.load(Ordering::SeqCst) % 10 == 0 {
            log::debug!("音频帧统计: samples={}, max={}, avg={}", pcm_data.len(), max_amplitude, avg_amplitude);
        }

        let mut bytes = BytesMut::with_capacity(pcm_data.len() * 2);
        for sample in pcm_data {
            bytes.put_i16_le(*sample);
        }

        let compressed = Self::gzip_compress(&bytes)?;
        let seq = self.sequence.fetch_add(1, Ordering::SeqCst);
        let message = Self::build_audio_request(seq, false, &compressed);

        self.send_binary(&message).await
    }

    /// 完成录音，发送结束信号
    pub async fn finish_audio(&self) -> Result<(), String> {
        let seq = self.sequence.load(Ordering::SeqCst);
        let message = Self::build_audio_request(-seq, true, &[]);

        log::info!("发送音频结束信号: seq={}", -seq);
        self.send_binary(&message).await
    }

    /// 等待最终结果
    pub async fn wait_for_final_result(&self, timeout_ms: u64) -> Result<Option<AsrResult>, String> {
        let rx = {
            let mut guard = self.final_result_rx.lock().await;
            guard.take()
        };

        if let Some(rx) = rx {
            let timeout = tokio::time::Duration::from_millis(timeout_ms);
            match tokio::time::timeout(timeout, rx).await {
                Ok(Ok(result)) => Ok(Some(result)),
                Ok(Err(_)) => {
                    log::warn!("最终结果通道已关闭");
                    Ok(None)
                }
                Err(_) => {
                    log::warn!("等待最终结果超时");
                    Ok(None)
                }
            }
        } else {
            Ok(None)
        }
    }

    /// 关闭连接
    pub async fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let mut sink = self.ws_sink.lock().await;
        if let Some(ref mut s) = *sink {
            let _ = s.close().await;
        }
        *sink = None;
        log::info!("火山引擎 ASR 连接已关闭");
    }

    // ==================== 消息构建 ====================

    fn build_full_client_request(sequence: i32, payload: &[u8]) -> Vec<u8> {
        let mut message = BytesMut::with_capacity(12 + payload.len());
        message.put_u8((protocol::VERSION << 4) | protocol::HEADER_SIZE);
        message.put_u8((protocol::MSG_FULL_CLIENT_REQUEST << 4) | protocol::FLAG_POS_SEQUENCE);
        message.put_u8((protocol::SERIAL_JSON << 4) | protocol::COMPRESS_GZIP);
        message.put_u8(0x00);
        message.put_i32(sequence);
        message.put_u32(payload.len() as u32);
        message.extend_from_slice(payload);
        message.to_vec()
    }

    fn build_audio_request(sequence: i32, is_final: bool, payload: &[u8]) -> Vec<u8> {
        let mut message = BytesMut::with_capacity(12 + payload.len());
        message.put_u8((protocol::VERSION << 4) | protocol::HEADER_SIZE);
        let flags = if is_final { protocol::FLAG_NEG_SEQUENCE } else { protocol::FLAG_POS_SEQUENCE };
        message.put_u8((protocol::MSG_AUDIO_ONLY_REQUEST << 4) | flags);
        let compression = if payload.is_empty() { protocol::COMPRESS_NONE } else { protocol::COMPRESS_GZIP };
        message.put_u8((protocol::SERIAL_NONE << 4) | compression);
        message.put_u8(0x00);
        message.put_i32(sequence);
        message.put_u32(payload.len() as u32);
        if !payload.is_empty() {
            message.extend_from_slice(payload);
        }
        message.to_vec()
    }

    // ==================== 响应解析 ====================

    fn parse_response(data: &[u8]) -> Option<ServerMessage> {
        if data.len() < 4 {
            return None;
        }

        let msg_type = (data[1] >> 4) & 0x0F;
        let msg_flags = data[1] & 0x0F;
        let compression = data[2] & 0x0F;

        match msg_type {
            protocol::MSG_SERVER_ACK => {
                if data.len() < 8 { return None; }
                let mut buf = &data[4..];
                let sequence = buf.get_i32();
                Some(ServerMessage::Ack { sequence })
            }
            protocol::MSG_FULL_SERVER_RESPONSE => {
                if data.len() < 12 { return None; }
                let mut buf = &data[4..];
                let sequence = buf.get_i32();
                let payload_size = buf.get_u32() as usize;

                if data.len() < 12 + payload_size { return None; }
                let payload = &data[12..12 + payload_size];

                let decompressed = if compression == protocol::COMPRESS_GZIP {
                    Self::gzip_decompress(payload).ok()?
                } else {
                    payload.to_vec()
                };

                let is_final = sequence < 0 || msg_flags == protocol::FLAG_NEG_SEQUENCE;

                if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&decompressed) {
                    let text = Self::extract_text_from_response(&json);
                    Some(ServerMessage::Result { text, is_final })
                } else {
                    None
                }
            }
            protocol::MSG_SERVER_ERROR => {
                if data.len() < 12 { return None; }
                let mut buf = &data[4..];
                let code = buf.get_i32();
                let msg_size = buf.get_u32() as usize;

                let message = if data.len() >= 12 + msg_size {
                    let msg_data = &data[12..12 + msg_size];
                    let decompressed = if compression == protocol::COMPRESS_GZIP {
                        Self::gzip_decompress(msg_data).unwrap_or_else(|_| msg_data.to_vec())
                    } else {
                        msg_data.to_vec()
                    };
                    String::from_utf8_lossy(&decompressed).to_string()
                } else {
                    "未知错误".to_string()
                };

                Some(ServerMessage::Error { code, message })
            }
            _ => None,
        }
    }

    fn extract_text_from_response(json: &serde_json::Value) -> String {
        if let Some(text) = json.get("result").and_then(|r| r.get("text")).and_then(|t| t.as_str()) {
            return text.to_string();
        }
        if let Some(utterances) = json.get("result").and_then(|r| r.get("utterances")).and_then(|u| u.as_array()) {
            let texts: Vec<&str> = utterances
                .iter()
                .filter_map(|u| u.get("text").and_then(|t| t.as_str()))
                .collect();
            if !texts.is_empty() {
                return texts.join("");
            }
        }
        if let Some(text) = json.get("text").and_then(|t| t.as_str()) {
            return text.to_string();
        }
        String::new()
    }

    // ==================== 工具函数 ====================

    fn gzip_compress(data: &[u8]) -> Result<Vec<u8>, String> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).map_err(|e| format!("GZIP 压缩失败: {}", e))?;
        encoder.finish().map_err(|e| format!("GZIP 完成失败: {}", e))
    }

    fn gzip_decompress(data: &[u8]) -> Result<Vec<u8>, String> {
        let mut decoder = GzDecoder::new(data);
        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed).map_err(|e| format!("GZIP 解压失败: {}", e))?;
        Ok(decompressed)
    }

    async fn send_binary(&self, data: &[u8]) -> Result<(), String> {
        let mut sink = self.ws_sink.lock().await;
        if let Some(ref mut s) = *sink {
            s.send(Message::Binary(data.to_vec().into()))
                .await
                .map_err(|e| format!("发送失败: {}", e))
        } else {
            Err("WebSocket 未连接".to_string())
        }
    }
}
