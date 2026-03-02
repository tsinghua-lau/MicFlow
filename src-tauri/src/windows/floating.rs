// 浮动窗口管理
// 透明、置顶、不可聚焦的毛玻璃风格小窗

use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// 浮动窗口标签（用于在代码中引用该窗口）
pub const FLOATING_WINDOW_LABEL: &str = "floating";

/// 保存显示浮动窗口前的活跃应用（用于 UI 点击后恢复焦点）
static PREVIOUS_APP: RwLock<Option<String>> = RwLock::new(None);

/// 记录主窗口在浮动窗口显示前是否可见
static MAIN_WINDOW_WAS_VISIBLE: AtomicBool = AtomicBool::new(false);

/// 创建浮动窗口
pub fn create_floating_window(app_handle: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    log::info!("创建浮动窗口...");

    // 获取光标所在显示器，计算底部居中位置（逻辑坐标）
    let (x, y) = get_default_position();

    let _window = WebviewWindowBuilder::new(
        app_handle,
        FLOATING_WINDOW_LABEL,
        WebviewUrl::App("floating.html".into()),
    )
    .title("MicFlow")
    .inner_size(360.0, 120.0)          // 小窗尺寸（容纳状态行 + 3行文字）
    .position(x, y)                     // 初始位置
    .decorations(false)                 // 无边框
    .transparent(true)                  // 透明背景
    .always_on_top(true)                // 始终置顶
    .resizable(false)                   // 不可调整大小
    .skip_taskbar(true)                 // 不在任务栏显示
    .focused(false)                     // 不获取焦点（关键：不影响当前文本输入）
    .visible(false)                     // 初始不可见
    .build()?;

    // macOS: 让浮动窗口点击时不激活 MicFlow app（防止设置窗口闪到最前面）
    #[cfg(target_os = "macos")]
    {
        configure_non_activating_window(&_window);
    }

    log::info!("浮动窗口创建成功");
    Ok(())
}

/// 显示浮动窗口（光标所在屏幕底部居中）
#[allow(dead_code)]
pub fn show_floating_window(app_handle: &AppHandle) -> Result<(), String> {
    // 在显示浮动窗口前，记录当前活跃的应用（用于 UI 点击后恢复焦点）
    #[cfg(target_os = "macos")]
    {
        if let Some(app_name) = get_frontmost_app() {
            log::debug!("记录当前活跃应用: {}", app_name);
            if let Ok(mut guard) = PREVIOUS_APP.write() {
                *guard = Some(app_name);
            }
        }
    }

    // 关键：隐藏主窗口，防止点击浮动窗口按钮时主窗口闪到最前面
    // 使用 Tauri 安全 API，不涉及 ObjC 调用
    if let Some(main_win) = app_handle.get_webview_window("main") {
        let was_visible = main_win.is_visible().unwrap_or(false);
        MAIN_WINDOW_WAS_VISIBLE.store(was_visible, Ordering::SeqCst);
        if was_visible {
            let _ = main_win.hide();
            log::debug!("[主窗口] 浮动窗口显示前隐藏主窗口");
        }
    }

    if let Some(window) = app_handle.get_webview_window(FLOATING_WINDOW_LABEL) {
        // 获取光标所在屏幕的底部居中位置（逻辑坐标）
        let (x, y) = get_default_position();
        // 使用 LogicalPosition，Tauri 会自动处理 DPI 缩放
        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
        window.show().map_err(|e| e.to_string())?;
        // 注意：不要调用 set_focus()！浮动窗口不应该抢夺焦点
    }
    Ok(())
}

/// 隐藏浮动窗口（不恢复主窗口）
#[allow(dead_code)]
pub fn hide_floating_window(app_handle: &AppHandle) -> Result<(), String> {
    if let Some(window) = app_handle.get_webview_window(FLOATING_WINDOW_LABEL) {
        window.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 恢复主窗口可见性（在前台应用切换完成后调用）
#[allow(dead_code)]
pub fn restore_main_window_if_needed(app_handle: &AppHandle) {
    if MAIN_WINDOW_WAS_VISIBLE.swap(false, Ordering::SeqCst) {
        if let Some(main_win) = app_handle.get_webview_window("main") {
            let _ = main_win.show();
            log::debug!("[主窗口] 恢复主窗口可见性");
        }
    }
}

/// 激活之前记录的应用（在 UI 触发插入文本前调用）
/// 解决点击浮动窗口按钮后焦点丢失的问题
#[allow(dead_code)]
pub fn activate_previous_app() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let app_name = PREVIOUS_APP
            .read()
            .ok()
            .and_then(|guard| guard.clone());

        if let Some(name) = app_name {
            log::info!("激活之前的应用: {}", name);
            activate_app_by_name(&name)?;
        } else {
            log::warn!("没有记录之前的应用，跳过激活");
        }
    }
    Ok(())
}

/// 获取当前最前端的应用名称
#[cfg(target_os = "macos")]
fn get_frontmost_app() -> Option<String> {
    use std::process::Command;

    let output = Command::new("osascript")
        .arg("-e")
        .arg(r#"tell application "System Events" to get name of first application process whose frontmost is true"#)
        .output()
        .ok()?;

    if output.status.success() {
        let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

/// 通过名称激活应用
#[cfg(target_os = "macos")]
fn activate_app_by_name(name: &str) -> Result<(), String> {
    use std::process::Command;

    // 使用 AppleScript 激活指定应用
    let script = format!(
        r#"tell application "{}" to activate"#,
        name.replace('"', r#"\""#)
    );

    let status = Command::new("osascript")
        .arg("-e")
        .arg(&script)
        .status()
        .map_err(|e| format!("执行 AppleScript 失败: {}", e))?;

    if !status.success() {
        return Err(format!("激活应用 {} 失败", name));
    }

    Ok(())
}

/// macOS: 将浮动窗口设为非激活窗口（点击不会激活 app）
/// 通过 ObjC runtime 动态创建子类：
/// - canBecomeKeyWindow 返回 NO（防止激活 app）
/// - isKeyWindow 返回 YES（让 WebView 认为自己是 key window，正常处理第一次点击）
#[cfg(target_os = "macos")]
fn configure_non_activating_window(window: &tauri::WebviewWindow) {
    use objc::declare::ClassDecl;
    use objc::runtime::{Object, Sel, Class, BOOL, YES, NO, class_getName};
    use objc::{sel, sel_impl, msg_send};
    use std::sync::Once;

    extern "C" {
        fn object_setClass(obj: *mut Object, cls: *const Class) -> *const Class;
    }

    static REGISTER_CLASS: Once = Once::new();
    static mut NON_ACTIVATING_CLASS: Option<&'static Class> = None;

    // 只注册一次子类
    REGISTER_CLASS.call_once(|| {
        let superclass = Class::get("NSWindow").unwrap();
        let mut decl = ClassDecl::new("MicFlowFloatingWindow", superclass).unwrap();

        // 覆盖 canBecomeKeyWindow → 返回 NO（窗口不会真正成为 key window）
        extern "C" fn can_become_key(_self: &Object, _sel: Sel) -> BOOL {
            NO
        }

        // 覆盖 canBecomeMainWindow → 返回 NO（窗口不会成为 main window）
        extern "C" fn can_become_main(_self: &Object, _sel: Sel) -> BOOL {
            NO
        }

        // 覆盖 isKeyWindow → 返回 YES（欺骗 WebView，让它正常处理鼠标事件）
        extern "C" fn is_key_window(_self: &Object, _sel: Sel) -> BOOL {
            YES
        }

        // 覆盖 _preventsActivation → 返回 YES
        // 这是 macOS 内部在鼠标点击时判断"是否应该激活此窗口所属应用"的关键方法
        // NSPanel + NSNonactivatingPanelMask 内部就是通过此方法返回 YES 来阻止激活的
        // 不覆盖此方法，点击浮动窗口会导致整个 MicFlow 应用被激活，主窗口随之闪到前面
        extern "C" fn prevents_activation(_self: &Object, _sel: Sel) -> BOOL {
            YES
        }

        unsafe {
            decl.add_method(
                sel!(canBecomeKeyWindow),
                can_become_key as extern "C" fn(&Object, Sel) -> BOOL,
            );
            decl.add_method(
                sel!(canBecomeMainWindow),
                can_become_main as extern "C" fn(&Object, Sel) -> BOOL,
            );
            decl.add_method(
                sel!(isKeyWindow),
                is_key_window as extern "C" fn(&Object, Sel) -> BOOL,
            );
            // _preventsActivation 是 NSWindow 的私有方法，用于控制点击是否激活应用
            let prevents_sel = Sel::register("_preventsActivation");
            decl.add_method(
                prevents_sel,
                prevents_activation as extern "C" fn(&Object, Sel) -> BOOL,
            );
        }

        let cls = decl.register();
        unsafe {
            NON_ACTIVATING_CLASS = Some(cls);
        }
        log::info!("[浮动窗口] 注册 MicFlowFloatingWindow 子类 (canBecomeKey=NO, isKey=YES, _preventsActivation=YES)");
    });

    // 将窗口的 isa 指针替换为我们的子类
    if let Ok(ns_window) = window.ns_window() {
        unsafe {
            let ns_window = ns_window as *mut Object;
            let cls_name = class_getName((*ns_window).class());
            log::debug!(
                "[浮动窗口] 原始窗口类: {:?}",
                std::ffi::CStr::from_ptr(cls_name)
            );

            if let Some(new_class) = NON_ACTIVATING_CLASS {
                object_setClass(ns_window, new_class);
                log::info!("[浮动窗口] 已设为非激活窗口 (canBecomeKeyWindow=NO)");
            }

            // 关键：设置 collectionBehavior 防止点击时激活应用
            // NSWindowCollectionBehaviorCanJoinAllSpaces = 1 << 0
            // NSWindowCollectionBehaviorStationary = 1 << 4 (防止被 Expose/Mission Control 影响)
            // NSWindowCollectionBehaviorIgnoresCycle = 1 << 6 (Cmd+` 不会切换到此窗口)
            // NSWindowCollectionBehaviorFullScreenAuxiliary = 1 << 8 (全屏时作为辅助窗口)
            let behavior: u64 = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
            let _: () = msg_send![ns_window, setCollectionBehavior: behavior];
            log::info!("[浮动窗口] 设置 collectionBehavior = {}", behavior);

            // 设置窗口层级为浮动窗口层级（高于普通窗口，但低于模态窗口）
            // NSFloatingWindowLevel = 3
            let _: () = msg_send![ns_window, setLevel: 3i64];
            log::info!("[浮动窗口] 设置窗口层级为 NSFloatingWindowLevel");

            // 关键：设置 hidesOnDeactivate = NO，防止应用失去焦点时窗口消失
            let _: () = msg_send![ns_window, setHidesOnDeactivate: NO];
            log::info!("[浮动窗口] 设置 hidesOnDeactivate = NO");
        }
    }
}

/// 浮动窗口配置
mod config {
    /// 窗口宽度
    pub const WINDOW_WIDTH: f64 = 360.0;
    /// 窗口距离屏幕底部的距离
    pub const BOTTOM_MARGIN: f64 = 120.0;
}

/// 获取默认位置（光标所在屏幕底部居中，返回逻辑坐标）
fn get_default_position() -> (f64, f64) {
    #[cfg(target_os = "macos")]
    {
        use cocoa::appkit::{NSEvent, NSScreen};
        use cocoa::base::{id, nil};
        use cocoa::foundation::NSArray;

        unsafe {
            // 获取当前鼠标位置（macOS 屏幕坐标，原点在左下角）
            let mouse_location = NSEvent::mouseLocation(nil);
            let mouse_x = mouse_location.x;
            let mouse_y = mouse_location.y;

            log::info!("鼠标位置: ({}, {})", mouse_x, mouse_y);

            // 获取所有屏幕
            let screens = NSScreen::screens(nil);
            let screen_count = NSArray::count(screens);

            log::info!("检测到 {} 个显示器", screen_count);

            // 遍历所有屏幕，找到包含鼠标的屏幕
            let mut target_screen: id = nil;
            for i in 0..screen_count {
                let screen: id = NSArray::objectAtIndex(screens, i);
                let frame = NSScreen::frame(screen);

                // macOS 坐标系：原点在主显示器左下角
                // frame.origin 是屏幕左下角坐标
                let screen_left = frame.origin.x;
                let screen_bottom = frame.origin.y;
                let screen_right = screen_left + frame.size.width;
                let screen_top = screen_bottom + frame.size.height;

                log::info!(
                    "显示器 {}: origin=({}, {}), size={}x{}",
                    i,
                    frame.origin.x,
                    frame.origin.y,
                    frame.size.width,
                    frame.size.height
                );

                // 检查鼠标是否在这个屏幕内
                if mouse_x >= screen_left
                    && mouse_x < screen_right
                    && mouse_y >= screen_bottom
                    && mouse_y < screen_top
                {
                    target_screen = screen;
                    log::info!("鼠标在显示器 {} 上", i);
                    break;
                }
            }

            // 如果没找到（理论上不应该），使用主显示器
            if target_screen == nil {
                log::warn!("未找到包含鼠标的显示器，使用主显示器");
                target_screen = NSScreen::mainScreen(nil);
            }

            if target_screen != nil {
                let frame = NSScreen::frame(target_screen);

                // 使用逻辑坐标（点），Tauri 会自动处理 DPI 缩放
                let screen_width = frame.size.width;
                let screen_height = frame.size.height;
                let screen_origin_x = frame.origin.x;
                let screen_origin_y = frame.origin.y;

                // 计算窗口位置（相对于该显示器）
                // X: 在该显示器上水平居中
                let window_x = screen_origin_x + (screen_width - config::WINDOW_WIDTH) / 2.0;

                // Y: macOS 坐标系原点在左下角，但 Tauri 使用左上角原点
                // 需要转换坐标系：Tauri Y = 主屏幕高度 - macOS Y - 窗口高度
                // 我们希望窗口底边距离屏幕底部 BOTTOM_MARGIN
                // 在 macOS 坐标系中，窗口底边 Y = screen_origin_y + BOTTOM_MARGIN
                // 窗口顶边 Y = screen_origin_y + BOTTOM_MARGIN + WINDOW_HEIGHT
                // 但 Tauri position 使用的是屏幕左上角为原点
                // 所以 Tauri Y = screen_height - BOTTOM_MARGIN - WINDOW_HEIGHT（相对于该显示器）

                // 获取主显示器高度用于坐标转换
                let main_screen = NSScreen::mainScreen(nil);
                let main_frame = NSScreen::frame(main_screen);
                let main_screen_height = main_frame.size.height;

                // macOS 坐标系中窗口顶边的 Y 坐标
                // 窗口底边距离显示器底部 BOTTOM_MARGIN，窗口高度约 120
                let window_height = 120.0; // 窗口高度
                let macos_window_top_y = screen_origin_y + config::BOTTOM_MARGIN + window_height;

                // 转换为 Tauri 坐标系（左上角原点）
                // Tauri Y = 主屏幕高度 - macOS Y
                let window_y = main_screen_height - macos_window_top_y;

                log::info!(
                    "目标显示器: origin=({}, {}), size={}x{}, 主屏高度={}, 窗口位置: ({}, {})",
                    screen_origin_x,
                    screen_origin_y,
                    screen_width,
                    screen_height,
                    main_screen_height,
                    window_x,
                    window_y
                );

                return (window_x, window_y);
            }
        }
    }

    // 非 macOS 或获取失败时的默认值
    log::warn!("无法获取屏幕尺寸，使用默认值");
    let screen_width = 1440.0;
    let screen_height = 900.0;
    let x = (screen_width - config::WINDOW_WIDTH) / 2.0;
    let y = screen_height - config::BOTTOM_MARGIN;
    (x, y)
}
