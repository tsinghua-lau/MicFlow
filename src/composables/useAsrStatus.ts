// ASR 状态 composable - 订阅后端 ASR 事件

import { ref, onMounted, onUnmounted } from 'vue'
import type { AsrStatus, AsrResult, HotkeyMode } from '@/types/asr'
import { onAsrStatus, onAsrResult, onAsrError, onHotkeyPressed, onHotkeyReleased, onAudioLevel, getAsrStatus } from '@/lib/tauri-events'
import type { UnlistenFn } from '@tauri-apps/api/event'

export function useAsrStatus() {
  const status = ref<AsrStatus>('idle')
  const interimText = ref('')
  const finalText = ref('')
  const error = ref<string | null>(null)
  const audioLevel = ref(0)
  const hotkeyMode = ref<HotkeyMode>('none')

  const unlisteners: UnlistenFn[] = []

  onMounted(async () => {
    // 获取初始状态
    try {
      status.value = await getAsrStatus()
    } catch (e) {
      console.error('获取 ASR 状态失败:', e)
    }

    // 监听热键按下，立即清空上次的文字，并记录模式
    unlisteners.push(
      await onHotkeyPressed((mode) => {
        interimText.value = ''
        finalText.value = ''
        error.value = null
        audioLevel.value = 0
        hotkeyMode.value = mode
      })
    )

    // 监听热键松开，重置模式
    unlisteners.push(
      await onHotkeyReleased(() => {
        hotkeyMode.value = 'none'
      })
    )

    // 监听状态变化
    unlisteners.push(
      await onAsrStatus((newStatus) => {
        status.value = newStatus
        error.value = null
        // 状态变为 idle 时重置音量和模式
        if (newStatus === 'idle' || newStatus === 'done') {
          audioLevel.value = 0
          hotkeyMode.value = 'none'
        }
      })
    )

    // 监听识别结果
    unlisteners.push(
      await onAsrResult((result: AsrResult) => {
        if (result.isFinal) {
          finalText.value = result.text
          interimText.value = ''
        } else {
          interimText.value = result.text
        }
      })
    )

    // 监听错误
    unlisteners.push(
      await onAsrError((errMsg) => {
        error.value = errMsg
        status.value = 'error'
        audioLevel.value = 0
      })
    )

    // 监听音频音量级别
    unlisteners.push(
      await onAudioLevel((level) => {
        audioLevel.value = level
      })
    )
  })

  onUnmounted(() => {
    unlisteners.forEach((unlisten) => unlisten())
  })

  /** 是否正在录音 */
  const isRecording = () =>
    status.value === 'listening' || status.value === 'connecting'

  /** 是否有文字显示 */
  const hasText = () =>
    interimText.value.length > 0 || finalText.value.length > 0

  /** 当前显示的文字 */
  const displayText = () =>
    finalText.value || interimText.value

  return {
    status,
    interimText,
    finalText,
    error,
    audioLevel,
    hotkeyMode,
    isRecording,
    hasText,
    displayText,
  }
}
