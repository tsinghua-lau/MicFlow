// 主窗口管理 - 标题栏颜色设置与重建

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const MAIN_WINDOW_LABEL: &str = "main";

/// 重建主窗口
pub fn recreate_main_window(app_handle: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(existing) = app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = existing.destroy();
    }

    WebviewWindowBuilder::new(
        app_handle,
        MAIN_WINDOW_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("")
    .inner_size(620.0, 480.0)
    .title_bar_style(tauri::TitleBarStyle::Overlay)
    .resizable(false)
    .fullscreen(false)
    .center()
    .visible(false)
    .build()
    .map_err(|e| format!("重建主窗口失败: {}", e))
}

/// 设置主窗口标题栏背景颜色
/// dark: true 为深色主题（黑色），false 为浅色主题（白色）
#[cfg(target_os = "macos")]
pub fn set_titlebar_color(app_handle: &AppHandle, dark: bool) {
    use cocoa::appkit::NSColor;
    use cocoa::base::{id, nil};
    use objc::{msg_send, sel, sel_impl};

    if let Some(window) = app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
        if let Ok(ns_window) = window.ns_window() {
            unsafe {
                let ns_window = ns_window as id;

                // 创建颜色：深色主题用纯黑，浅色主题用白色
                let color: id = if dark {
                    // 纯黑色 #000000
                    NSColor::colorWithRed_green_blue_alpha_(nil, 0.0, 0.0, 0.0, 1.0)
                } else {
                    // 纯白色 #ffffff
                    NSColor::colorWithRed_green_blue_alpha_(nil, 1.0, 1.0, 1.0, 1.0)
                };

                // 设置窗口背景颜色
                let _: () = msg_send![ns_window, setBackgroundColor: color];

                // 设置标题栏与内容融合（让背景色延伸到标题栏）
                let _: () = msg_send![ns_window, setTitlebarAppearsTransparent: true];

                log::info!("设置标题栏颜色: {}", if dark { "深色" } else { "浅色" });
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_titlebar_color(_app_handle: &AppHandle, _dark: bool) {
    // 非 macOS 平台不支持
}
