# Bug 修复：免提模式点击按钮导致主窗口闪烁

## 问题描述

在免提（Hands-Free）模式下，浮动转录窗口（`TranscriptionWindow.vue`）上有确认和取消按钮。点击这两个按钮时，**主窗口（设置页面 `App.vue`）会短暂闪到显示器最顶层**，然后又恢复到原来的层级。

## 根因分析

### macOS 窗口激活机制

在 macOS 上，当用户点击一个应用的窗口时，**整个应用**会被激活（成为 active app）。这意味着同一应用的**所有可见窗口**都会被带到前面。

MicFlow 有两个窗口：
- **主窗口**（`main`）：设置页面，普通 NSWindow
- **浮动窗口**（`floating`）：转录显示，置顶透明小窗

当用户点击浮动窗口上的按钮时：
1. macOS 检测到鼠标点击 → 激活 MicFlow 应用
2. 应用被激活 → **主窗口也被提升到前面**（闪烁出现）
3. `confirm_recording` / `cancel_recording` 代码执行 → 激活之前的应用
4. 之前的应用回到前面 → 主窗口被挡住（闪烁消失）

**关键点**：步骤 2 发生在步骤 3 之前，是 macOS 窗口管理器的自动行为，无法通过代码在事后阻止。

### 尝试过但不够的方案

| 方案 | 原理 | 结果 |
|------|------|------|
| `canBecomeKeyWindow = NO` | 阻止窗口成为 key window | 只阻止了键盘焦点，**不能阻止应用激活** |
| `canBecomeMainWindow = NO` | 阻止窗口成为 main window | 同上，不能阻止应用激活 |
| `_preventsActivation = YES` | NSWindow 私有方法，NSPanel 用此方法阻止激活 | 对 NSWindow 子类可能不生效（macOS 可能只对 NSPanel 检查此方法） |
| `setCollectionBehavior` | 控制窗口在 Spaces/Mission Control 中的行为 | 不影响应用激活 |
| `setLevel` / `orderBack` (ObjC) | 直接修改主窗口层级或排序 | **在异步线程调用 ObjC UI API 导致崩溃**（Tokio 运行时不是主线程） |

### 最终方案

既然无法阻止 macOS 激活应用，就确保**激活时主窗口不在屏幕上**：

1. **显示浮动窗口前**：用 Tauri 安全 API 隐藏主窗口（`main_win.hide()`）
2. **浮动窗口关闭后**：在前台应用切换完成后，再恢复主窗口

这样即使 MicFlow 被激活，因为主窗口已隐藏，用户看不到任何闪烁。

## 修改的文件

### 1. `src-tauri/src/windows/floating.rs`

**新增状态变量**：

```rust
static MAIN_WINDOW_WAS_VISIBLE: AtomicBool = AtomicBool::new(false);
```

**修改 `show_floating_window`**：在显示浮动窗口前隐藏主窗口。

```rust
pub fn show_floating_window(app_handle: &AppHandle) -> Result<(), String> {
    // ... 记录当前活跃应用 ...

    // 关键：隐藏主窗口，防止点击浮动窗口按钮时主窗口闪到最前面
    if let Some(main_win) = app_handle.get_webview_window("main") {
        let was_visible = main_win.is_visible().unwrap_or(false);
        MAIN_WINDOW_WAS_VISIBLE.store(was_visible, Ordering::SeqCst);
        if was_visible {
            let _ = main_win.hide();
        }
    }

    // ... 显示浮动窗口 ...
}
```

**修改 `hide_floating_window`**：仅隐藏浮动窗口，**不再**在此函数中恢复主窗口。

```rust
pub fn hide_floating_window(app_handle: &AppHandle) -> Result<(), String> {
    if let Some(window) = app_handle.get_webview_window(FLOATING_WINDOW_LABEL) {
        window.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}
```

**新增 `restore_main_window_if_needed`**：由调用方在正确时机（前台应用切换完成后）调用。

```rust
pub fn restore_main_window_if_needed(app_handle: &AppHandle) {
    if MAIN_WINDOW_WAS_VISIBLE.swap(false, Ordering::SeqCst) {
        if let Some(main_win) = app_handle.get_webview_window("main") {
            let _ = main_win.show();
        }
    }
}
```

**增强 `configure_non_activating_window`**（辅助防护）：

- `canBecomeMainWindow = NO`
- `_preventsActivation = YES`（NSWindow 私有方法）
- `setCollectionBehavior`（Stationary + IgnoresCycle + FullScreenAuxiliary）
- `setHidesOnDeactivate = NO`

### 2. `src-tauri/src/commands/settings.rs`

**修改 `confirm_recording`**：在正确时机恢复主窗口。

```
隐藏浮动窗口 → 激活之前的应用 → 等待150ms → 恢复主窗口 → 停止录音插入文本
```

**修改 `cancel_recording`**：
- 新增 `app_handle` 参数
- 添加隐藏浮动窗口、激活之前应用、恢复主窗口的逻辑

### 3. `src-tauri/src/services/push_to_talk/orchestrator.rs`

在 `stop()` 和 `cancel()` 中所有调用 `hide_floating_window` 的地方之后，添加 `restore_main_window_if_needed` 调用。

## 正确的时序（修复后）

### 免提模式点击确认按钮

```
用户按下免提热键
  → show_floating_window()
    → 记录主窗口可见状态
    → 隐藏主窗口（Tauri API）   ← 关键
    → 显示浮动窗口

用户点击确认按钮
  → macOS 激活 MicFlow（主窗口已隐藏，无闪烁）
  → confirm_recording() 执行：
    1. hide_floating_window()      — 仅隐藏浮动窗口
    2. activate_previous_app()     — 切换回之前的应用
    3. sleep(150ms)                — 等待焦点切换完成
    4. restore_main_window_if_needed() — 恢复主窗口（在后台，不可见）
    5. orchestrator.stop()         — 停止录音，插入文本
```

### PTT 模式松开热键

```
用户按下 PTT 热键
  → show_floating_window()
    → 隐藏主窗口
    → 显示浮动窗口

用户松开热键
  → orchestrator.stop() 执行：
    1. 停止录音
    2. 等待 ASR 结果
    3. hide_floating_window()              — 隐藏浮动窗口
    4. sleep(150ms)                        — 等待焦点自然回到原应用
    5. restore_main_window_if_needed()     — 恢复主窗口
    6. 插入文本
```

## 关键教训

1. **macOS ObjC UI 操作必须在主线程执行**。在 Tokio async runtime 线程上调用 `setLevel:`、`orderBack:` 等 NSWindow 方法会导致程序崩溃。使用 Tauri 提供的安全 API（`window.hide()`/`window.show()`）可以避免这个问题。

2. **`_preventsActivation` 是 NSPanel 的内部机制**，对 NSWindow 子类可能不生效。在 Tauri 中 WebviewWindow 基于 NSWindow 而非 NSPanel，因此无法完全通过 ObjC 子类化来阻止应用激活。

3. **窗口恢复的时机至关重要**。恢复主窗口必须在前台应用切换完成**之后**，否则会导致主窗口在前台短暂可见（闪烁）。
