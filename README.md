# MicFlow

![Preview](preview/one.png)

MicFlow 是一个基于 Tauri 构建的 macOS 全局语音转文字工具。用户按住快捷键开始录音，松开后即可将识别结果自动输入到当前光标所在位置，适合聊天、写作、搜索、命令输入等场景。

项目当前使用火山引擎 ASR 服务完成实时识别，前端基于 Vue 3 + TypeScript，后端基于 Rust，面向 macOS 桌面环境。

## 功能特性

- 全局热键触发语音输入，默认按住 `Option` 开始录音
- 支持 Push-to-Talk 模式和免提模式
- 实时显示转写状态与中间识别结果
- 录音结束后自动将文本输入到当前应用
- 支持托盘图标显示/隐藏
- 支持深色/浅色主题切换
- 支持在设置页动态修改热键和 ASR 配置

## 工作方式

MicFlow 的核心流程如下：

1. 全局热键监听到按键按下
2. 显示悬浮转录窗并启动麦克风录音
3. 通过 WebSocket 将 PCM 音频流发送到火山引擎 ASR
4. 前端实时接收中间结果和最终结果
5. 热键松开或再次触发停止后，自动将文本插入到当前光标位置

默认模式：

- `按住说话`：按下开始录音，松开停止并输入
- `免提模式`：按一次开始录音，再按一次停止并输入

## 技术栈

- 前端：Vue 3、TypeScript、Vite、Tailwind CSS
- 桌面容器：Tauri 2
- 后端：Rust、Tokio
- 音频采集：CPAL
- 语音识别：火山引擎 ASR WebSocket
- 文本输入：macOS 辅助功能 + 键盘模拟

## 运行环境

- macOS 10.15 或更高版本
- Node.js 18+
- Rust 1.77.2+
- Xcode Command Line Tools
- 可用的火山引擎语音识别服务账号与凭证

## 常用命令

```bash
# 前端开发
npm run dev

# Tauri CLI
npm run tauri dev

# 前端构建
npm run build

# TypeScript 类型检查
npx vue-tsc --noEmit

# Rust 检查
cd src-tauri && cargo check

# Rust 测试
cd src-tauri && cargo test
```

## 使用说明

### 首次运行

首次使用建议完成以下配置：

1. 打开设置页，填写火山引擎 ASR 配置
2. 为应用授予麦克风权限
3. 为应用授予辅助功能权限后重启应用
4. 根据习惯设置全局热键和是否开启免提模式

### 日常使用

- 按住 `Option`（区分左右键） 开始讲话
- 松开按键后，MicFlow 会等待最终识别结果并自动输入文字
- 如果配置了免提热键，可按一次开始、再按一次结束
