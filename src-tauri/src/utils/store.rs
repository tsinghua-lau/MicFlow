// 配置持久化存储
// 保存到 ~/.micflow/config.json

use crate::services::hotkey::HotkeyConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// 应用设置（持久化）
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppSettings {
    pub app_id: String,
    pub access_token: String,
    pub resource_id: String,
    pub show_tray_icon: bool,
    #[serde(default = "default_dark_mode")]
    pub dark_mode: bool,
    #[serde(default)]
    pub hotkey: HotkeyConfig,
    #[serde(default)]
    pub hands_free_hotkey: Option<HotkeyConfig>,
}

fn default_dark_mode() -> bool {
    true
}

impl AppSettings {
    pub fn new() -> Self {
        Self {
            app_id: String::new(),
            access_token: String::new(),
            resource_id: "volc.bigasr.sauc.duration".to_string(),
            show_tray_icon: true,
            dark_mode: true,
            hotkey: HotkeyConfig::default(),
            hands_free_hotkey: None,
        }
    }
}

/// 获取配置文件路径 ~/.micflow/config.json
fn get_config_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".micflow").join("config.json"))
}

/// 加载设置（从文件或返回默认值）
pub fn load_settings() -> AppSettings {
    let Some(config_path) = get_config_path() else {
        log::warn!("无法获取 home 目录，使用默认配置");
        return AppSettings::new();
    };

    if !config_path.exists() {
        log::info!("配置文件不存在，使用默认配置");
        return AppSettings::new();
    }

    match fs::read_to_string(&config_path) {
        Ok(content) => match serde_json::from_str(&content) {
            Ok(settings) => {
                log::info!("配置已从 {:?} 加载", config_path);
                settings
            }
            Err(e) => {
                log::error!("解析配置文件失败: {}", e);
                AppSettings::new()
            }
        },
        Err(e) => {
            log::error!("读取配置文件失败: {}", e);
            AppSettings::new()
        }
    }
}

/// 保存设置到文件
pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let config_path = get_config_path().ok_or("无法获取 home 目录")?;

    // 确保目录存在
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {}", e))?;
    }

    let content =
        serde_json::to_string_pretty(settings).map_err(|e| format!("序列化配置失败: {}", e))?;

    fs::write(&config_path, content).map_err(|e| format!("写入配置文件失败: {}", e))?;

    log::info!("配置已保存到 {:?}", config_path);
    Ok(())
}
