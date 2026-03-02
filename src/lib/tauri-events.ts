// Tauri 事件和命令封装

import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { AppSettings, AsrConfig, AsrResult, AsrStatus, HotkeyConfig, HotkeyMode, PermissionStatus, PermissionType } from '@/types/asr'

// ===== Tauri Commands（调用 Rust 后端） =====

/** 启动 ASR 会话 */
export async function startAsr(): Promise<void> {
  return invoke('start_asr')
}

/** 停止 ASR 会话 */
export async function stopAsr(): Promise<void> {
  return invoke('stop_asr')
}

/** 获取当前 ASR 状态 */
export async function getAsrStatus(): Promise<AsrStatus> {
  return invoke('get_asr_status')
}

/** 获取 ASR 配置 */
export async function getAsrConfig(): Promise<AsrConfig | null> {
  return invoke('get_asr_config')
}

/** 设置 ASR 配置 */
export async function setAsrConfig(config: AsrConfig): Promise<void> {
  return invoke('set_asr_config', { config })
}

/** 检查权限 */
export async function checkPermissions(): Promise<PermissionStatus> {
  return invoke('check_permissions')
}

/** 请求权限 */
export async function requestPermission(permissionType: PermissionType): Promise<void> {
  return invoke('request_permission', { permissionType })
}

// ===== 设置相关命令 =====

/** 获取所有设置 */
export async function getSettings(): Promise<AppSettings> {
  return invoke('get_settings')
}

/** 保存设置 */
export async function saveSettings(settings: AppSettings): Promise<void> {
  return invoke('save_settings', { settings })
}

/** 更新热键配置（运行时立即生效） */
export async function updateHotkey(config: HotkeyConfig): Promise<void> {
  return invoke('update_hotkey', { config })
}

/** 获取当前热键配置 */
export async function getHotkey(): Promise<HotkeyConfig> {
  return invoke('get_hotkey')
}

/** 开始热键录制模式 */
export async function startHotkeyRecording(): Promise<void> {
  return invoke('start_hotkey_recording')
}

/** 停止热键录制模式 */
export async function stopHotkeyRecording(): Promise<void> {
  return invoke('stop_hotkey_recording')
}

/** 监听热键录制更新（显示当前按下的键） */
export function onHotkeyRecordingUpdate(callback: (config: HotkeyConfig) => void): Promise<UnlistenFn> {
  return listen<HotkeyConfig>('hotkey:recording_update', (event) => {
    callback(event.payload)
  })
}

/** 监听热键录制完成 */
export function onHotkeyRecordingComplete(callback: (config: HotkeyConfig) => void): Promise<UnlistenFn> {
  return listen<HotkeyConfig>('hotkey:recording_complete', (event) => {
    callback(event.payload)
  })
}

/** 设置托盘图标显示/隐藏 */
export async function setTrayVisible(visible: boolean): Promise<void> {
  return invoke('set_tray_visible', { visible })
}

/** 设置标题栏颜色（深色/浅色主题） */
export async function setTitlebarColor(dark: boolean): Promise<void> {
  return invoke('set_titlebar_color', { dark })
}

/** 获取开机启动状态 */
export async function getAutostart(): Promise<boolean> {
  return invoke('get_autostart')
}

/** 设置开机启动 */
export async function setAutostart(enabled: boolean): Promise<void> {
  return invoke('set_autostart', { enabled })
}

/** 测试 ASR 连通性 */
export interface ConnectionTestResult {
  success: boolean
  message: string
  latency_ms: number | null
}

export async function testAsrConnection(appId: string, accessToken: string, resourceId: string): Promise<ConnectionTestResult> {
  return invoke('test_asr_connection', { appId, accessToken, resourceId })
}

// ===== Tauri Events（监听 Rust 后端事件） =====

/** 监听 ASR 状态变化 */
export function onAsrStatus(callback: (status: AsrStatus) => void): Promise<UnlistenFn> {
  return listen<AsrStatus>('asr:status', (event) => {
    callback(event.payload)
  })
}

/** 监听 ASR 识别结果 */
export function onAsrResult(callback: (result: AsrResult) => void): Promise<UnlistenFn> {
  return listen<AsrResult>('asr:result', (event) => {
    callback(event.payload)
  })
}

/** 监听 ASR 错误 */
export function onAsrError(callback: (error: string) => void): Promise<UnlistenFn> {
  return listen<string>('asr:error', (event) => {
    callback(event.payload)
  })
}

/** 监听热键按下（携带模式信息） */
export function onHotkeyPressed(callback: (mode: HotkeyMode) => void): Promise<UnlistenFn> {
  return listen<HotkeyMode>('hotkey:pressed', (event) => {
    callback(event.payload)
  })
}

/** 监听热键松开 */
export function onHotkeyReleased(callback: () => void): Promise<UnlistenFn> {
  return listen('hotkey:released', () => {
    callback()
  })
}

/** 监听音频音量级别 */
export function onAudioLevel(callback: (level: number) => void): Promise<UnlistenFn> {
  return listen<number>('audio:level', (event) => {
    callback(event.payload)
  })
}

// ===== 录音控制命令 =====

/** 确认录音（停止录音、插入文本、关闭窗口） */
export async function confirmRecording(): Promise<void> {
  return invoke('confirm_recording')
}

/** 取消录音（停止录音、关闭窗口，不插入文本） */
export async function cancelRecording(): Promise<void> {
  return invoke('cancel_recording')
}

// ===== 主题相关事件 =====

import { emit } from '@tauri-apps/api/event'

/** 发送主题变更事件（跨窗口同步） */
export async function emitThemeChange(darkMode: boolean): Promise<void> {
  return emit('theme:change', darkMode)
}

/** 监听主题变更事件 */
export function onThemeChange(callback: (darkMode: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>('theme:change', (event) => {
    callback(event.payload)
  })
}
