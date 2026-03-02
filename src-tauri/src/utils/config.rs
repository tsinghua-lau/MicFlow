// 配置加载工具

use crate::commands::asr::AsrConfig;
use crate::state::AppState;
use tauri::{AppHandle, Manager};

/// 从环境变量加载配置
pub fn load_config(app_handle: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    log::info!("加载配置...");

    // 加载 .env 文件（如果存在）
    let _ = dotenvy::dotenv();

    // 读取火山引擎配置
    let app_id = std::env::var("VOLCENGINE_APP_ID").unwrap_or_default();
    let access_token = std::env::var("VOLCENGINE_ACCESS_TOKEN").unwrap_or_default();
    let resource_id = std::env::var("VOLCENGINE_RESOURCE_ID")
        .unwrap_or_else(|_| "volc.bigasr.sauc.duration".to_string());

    if app_id.is_empty() || access_token.is_empty() {
        log::warn!("火山引擎配置缺失，请设置 VOLCENGINE_APP_ID 和 VOLCENGINE_ACCESS_TOKEN 环境变量");
        log::warn!("或者在应用内设置 ASR 配置");
    } else {
        log::info!("火山引擎配置已加载: app_id={}", app_id);

        // 将配置写入全局状态
        let state = app_handle.state::<AppState>();
        state.set_asr_config(AsrConfig {
            app_id,
            access_token,
            resource_id,
        });
    }

    Ok(())
}
