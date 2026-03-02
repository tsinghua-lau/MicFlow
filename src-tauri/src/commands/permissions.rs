// 权限相关命令

use serde::{Deserialize, Serialize};

/// 权限类型
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionType {
    Microphone,
    Accessibility,
}

/// 权限状态
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionStatus {
    pub microphone: bool,
    pub accessibility: bool,
}

/// 检查所有权限状态
#[tauri::command]
pub fn check_permissions() -> PermissionStatus {
    log::info!("检查权限状态");

    // TODO: 实际检查 macOS 权限
    // 麦克风权限：AVCaptureDevice.authorizationStatus(for: .audio)
    // 辅助功能权限：AXIsProcessTrusted()

    // 暂时返回模拟值
    PermissionStatus {
        microphone: false,
        accessibility: false,
    }
}

/// 请求特定权限
#[tauri::command]
pub fn request_permission(permission_type: PermissionType) -> Result<(), String> {
    log::info!("请求权限: {:?}", permission_type);

    match permission_type {
        PermissionType::Microphone => {
            // TODO: 请求麦克风权限
            // AVCaptureDevice.requestAccess(for: .audio)
            log::info!("请求麦克风权限");
        }
        PermissionType::Accessibility => {
            // TODO: 打开系统偏好设置 -> 安全性与隐私 -> 辅助功能
            // 使用 open "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
            log::info!("请求辅助功能权限");

            #[cfg(target_os = "macos")]
            {
                let _ = std::process::Command::new("open")
                    .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
                    .spawn();
            }
        }
    }

    Ok(())
}
