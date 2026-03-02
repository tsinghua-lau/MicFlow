// ASR 相关类型定义 - 与 Rust 后端 commands/asr.rs 保持一致

/** ASR 状态 */
export type AsrStatus = 'idle' | 'connecting' | 'listening' | 'processing' | 'done' | 'error'

/** ASR 识别结果 */
export interface AsrResult {
  type: 'interim' | 'final'
  text: string
  isFinal: boolean
}

/** ASR 配置 */
export interface AsrConfig {
  app_id: string
  access_token: string
  resource_id: string
}

/** 权限状态 */
export interface PermissionStatus {
  microphone: boolean
  accessibility: boolean
}

/** 权限类型 */
export type PermissionType = 'microphone' | 'accessibility'

/** 修饰键类型 */
export type ModifierKey = 'meta' | 'alt' | 'control' | 'shift' | 'fn'

/** 常规键类型 */
export type RegularKey =
  // 字母键
  | 'keya' | 'keyb' | 'keyc' | 'keyd' | 'keye' | 'keyf' | 'keyg' | 'keyh' | 'keyi'
  | 'keyj' | 'keyk' | 'keyl' | 'keym' | 'keyn' | 'keyo' | 'keyp' | 'keyq' | 'keyr'
  | 'keys' | 'keyt' | 'keyu' | 'keyv' | 'keyw' | 'keyx' | 'keyy' | 'keyz'
  // 数字键
  | 'num0' | 'num1' | 'num2' | 'num3' | 'num4' | 'num5' | 'num6' | 'num7' | 'num8' | 'num9'
  // 功能键
  | 'f1' | 'f2' | 'f3' | 'f4' | 'f5' | 'f6' | 'f7' | 'f8' | 'f9' | 'f10' | 'f11' | 'f12'
  // 特殊键
  | 'space' | 'return' | 'tab' | 'escape' | 'backspace' | 'delete'
  // 箭头键
  | 'up' | 'down' | 'left' | 'right'
  // 标点/符号键
  | 'minus' | 'equal' | 'leftbracket' | 'rightbracket' | 'backslash'
  | 'semicolon' | 'quote' | 'comma' | 'period' | 'slash' | 'grave'

/** 热键配置 */
export interface HotkeyConfig {
  modifiers: ModifierKey[]
  key: RegularKey | null
}

/** 热键模式 - 区分 PTT 和免提 */
export type HotkeyMode = 'none' | 'ptt' | 'handsfree'

/** 应用设置（持久化） */
export interface AppSettings {
  app_id: string
  access_token: string
  resource_id: string
  show_tray_icon: boolean
  dark_mode: boolean
  hotkey: HotkeyConfig
  hands_free_hotkey?: HotkeyConfig
}

/** 热键显示工具函数 */
export const MODIFIER_SYMBOLS: Record<ModifierKey, string> = {
  meta: '⌘',
  alt: '⌥',
  control: '⌃',
  shift: '⇧',
  fn: 'fn',
}

export const KEY_SYMBOLS: Record<RegularKey, string> = {
  // 字母键
  keya: 'A', keyb: 'B', keyc: 'C', keyd: 'D', keye: 'E', keyf: 'F', keyg: 'G',
  keyh: 'H', keyi: 'I', keyj: 'J', keyk: 'K', keyl: 'L', keym: 'M', keyn: 'N',
  keyo: 'O', keyp: 'P', keyq: 'Q', keyr: 'R', keys: 'S', keyt: 'T', keyu: 'U',
  keyv: 'V', keyw: 'W', keyx: 'X', keyy: 'Y', keyz: 'Z',
  // 数字键
  num0: '0', num1: '1', num2: '2', num3: '3', num4: '4',
  num5: '5', num6: '6', num7: '7', num8: '8', num9: '9',
  // 功能键
  f1: 'F1', f2: 'F2', f3: 'F3', f4: 'F4', f5: 'F5', f6: 'F6',
  f7: 'F7', f8: 'F8', f9: 'F9', f10: 'F10', f11: 'F11', f12: 'F12',
  // 特殊键
  space: '␣', return: '↵', tab: '⇥', escape: '⎋', backspace: '⌫', delete: '⌦',
  // 箭头键
  up: '↑', down: '↓', left: '←', right: '→',
  // 标点/符号键
  minus: '-', equal: '=', leftbracket: '[', rightbracket: ']', backslash: '\\',
  semicolon: ';', quote: "'", comma: ',', period: '.', slash: '/', grave: '`',
}

/** 将热键配置转为显示字符串 */
export function hotkeyToString(config: HotkeyConfig): string {
  const parts: string[] = []

  // 按照 macOS 习惯的顺序: Fn, Control, Option, Shift, Command
  if (config.modifiers.includes('fn')) parts.push(MODIFIER_SYMBOLS.fn)
  if (config.modifiers.includes('control')) parts.push(MODIFIER_SYMBOLS.control)
  if (config.modifiers.includes('alt')) parts.push(MODIFIER_SYMBOLS.alt)
  if (config.modifiers.includes('shift')) parts.push(MODIFIER_SYMBOLS.shift)
  if (config.modifiers.includes('meta')) parts.push(MODIFIER_SYMBOLS.meta)

  if (config.key) {
    parts.push(KEY_SYMBOLS[config.key])
  }

  return parts.join('')
}

/** 默认热键配置 */
export function defaultHotkeyConfig(): HotkeyConfig {
  return {
    modifiers: ['alt'],
    key: null,
  }
}
