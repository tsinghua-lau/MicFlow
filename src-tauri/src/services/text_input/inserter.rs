// 文本输入器 - macOS 上使用剪贴板粘贴方式插入文本
// 原项目 open-typeless 使用 @xitanggg/node-insert-text (CGEventKeyboardSetUnicodeString)
// enigo 的 fast_text 在某些情况下会导致崩溃，改用更稳定的剪贴板方式

#[cfg(target_os = "macos")]
use std::process::Command;

/// 文本输入器 - 在当前光标位置插入文本
pub struct TextInserter;

impl TextInserter {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }

    /// 在当前光标位置输入文本
    /// macOS 实现：将文本写入剪贴板，然后模拟 Cmd+V 粘贴
    pub fn insert_text(&mut self, text: &str) -> Result<(), String> {
        log::info!("插入文本: {}", text);

        #[cfg(target_os = "macos")]
        {
            self.insert_text_macos(text)?;
        }

        #[cfg(not(target_os = "macos"))]
        {
            log::warn!("非 macOS 平台，跳过文本插入");
        }

        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn insert_text_macos(&self, text: &str) -> Result<(), String> {
        // 1. 保存当前剪贴板内容
        let saved_clipboard = Self::get_clipboard();

        // 2. 将文本写入剪贴板
        Self::set_clipboard(text)?;

        // 3. 模拟 Cmd+V 粘贴
        Self::simulate_paste()?;

        // 4. 短暂等待粘贴完成
        std::thread::sleep(std::time::Duration::from_millis(50));

        // 5. 恢复原始剪贴板内容
        if let Some(saved) = saved_clipboard {
            let _ = Self::set_clipboard(&saved);
        }

        Ok(())
    }

    /// 获取剪贴板内容
    #[cfg(target_os = "macos")]
    fn get_clipboard() -> Option<String> {
        Command::new("pbpaste")
            .env("LANG", "en_US.UTF-8")  // 确保使用 UTF-8 编码
            .output()
            .ok()
            .and_then(|output| {
                if output.status.success() {
                    String::from_utf8(output.stdout).ok()
                } else {
                    None
                }
            })
    }

    /// 设置剪贴板内容
    #[cfg(target_os = "macos")]
    fn set_clipboard(text: &str) -> Result<(), String> {
        use std::io::Write;
        use std::process::Stdio;

        let mut child = Command::new("pbcopy")
            .env("LANG", "en_US.UTF-8")  // 确保使用 UTF-8 编码
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("启动 pbcopy 失败: {}", e))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(text.as_bytes())
                .map_err(|e| format!("写入剪贴板失败: {}", e))?;
        }

        child.wait().map_err(|e| format!("pbcopy 等待失败: {}", e))?;
        Ok(())
    }

    /// 使用 AppleScript 模拟 Cmd+V 粘贴
    #[cfg(target_os = "macos")]
    fn simulate_paste() -> Result<(), String> {
        // 使用 AppleScript 模拟 Cmd+V，避免直接操作 CGEvent 可能的线程问题
        let status = Command::new("osascript")
            .arg("-e")
            .arg(r#"tell application "System Events" to keystroke "v" using command down"#)
            .status()
            .map_err(|e| format!("执行 AppleScript 失败: {}", e))?;

        if !status.success() {
            return Err("AppleScript Cmd+V 模拟失败".to_string());
        }

        Ok(())
    }
}

impl Default for TextInserter {
    fn default() -> Self {
        Self::new().expect("TextInserter 初始化失败")
    }
}
