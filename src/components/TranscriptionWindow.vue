<script setup lang="ts">
/**
 * TranscriptionWindow - 浮动转录窗口
 *
 * 毛玻璃风格小窗，实时显示语音转录状态和文字。
 * 功能：
 * - 显示录音状态指示器（红色脉冲圆点）
 * - 实时显示正在识别的文字（灰色 = 中间结果，黑色 = 最终结果）
 * - 显示错误信息
 * - 支持不同状态的视觉反馈
 * - 支持深色/浅色主题
 * - 超过3行时自动向上滚动
 * - 免提模式下显示确认/取消按钮
 */

import { computed, ref, onMounted, onUnmounted, watch, nextTick } from 'vue'
import { useAsrStatus } from '@/composables/useAsrStatus'
import { getSettings, confirmRecording, cancelRecording, onThemeChange } from '@/lib/tauri-events'
import AudioVisualizer from '@/components/AudioVisualizer.vue'

const { status, interimText, finalText, error, audioLevel, hotkeyMode, isRecording, hasText } = useAsrStatus()

/** 深色模式 */
const isDarkMode = ref(true)

/** 文字区域引用，用于自动滚动 */
const textAreaRef = ref<HTMLElement | null>(null)

/** 取消监听函数 */
let unlistenTheme: (() => void) | null = null

/** 是否正在主动关闭浮窗 */
const isDismissing = ref(false)

onMounted(async () => {
  try {
    const settings = await getSettings()
    isDarkMode.value = settings.dark_mode ?? true
  } catch (e) {
    console.error('加载主题设置失败:', e)
  }

  // 监听主题变更事件（来自主窗口）
  unlistenTheme = await onThemeChange((darkMode) => {
    isDarkMode.value = darkMode
  })
})

onUnmounted(() => {
  // 清理事件监听
  if (unlistenTheme) {
    unlistenTheme()
    unlistenTheme = null
  }
})

/** 自动滚动到底部 */
const scrollToBottom = () => {
  nextTick(() => {
    if (textAreaRef.value) {
      textAreaRef.value.scrollTop = textAreaRef.value.scrollHeight
    }
  })
}

// 监听文字变化，自动滚动到底部
watch([interimText, finalText], scrollToBottom)

// 当新一轮录音开始或后端状态回到 idle 时，恢复浮窗显示能力
watch(status, (newStatus) => {
  if (newStatus === 'idle' || newStatus === 'connecting' || newStatus === 'listening') {
    isDismissing.value = false
  }
})

/** 状态文案映射 */
const statusLabel = computed(() => {
  switch (status.value) {
    case 'connecting':
      return '连接中...'
    case 'listening':
      return '正在听...'
    case 'processing':
      return '识别中...'
    case 'done':
      return ''
    case 'error':
      return '出错了'
    default:
      return ''
  }
})

/** 是否显示窗口内容 */
const isVisible = computed(() => {
  return status.value !== 'idle' && !isDismissing.value
})

/** 是否处于免提模式 */
const isHandsFree = computed(() => {
  return hotkeyMode.value === 'handsfree'
})

/** 确认识别结果 */
const handleConfirm = async () => {
  isDismissing.value = true
  try {
    await confirmRecording()
  } catch (e) {
    isDismissing.value = false
    console.error('确认录音失败:', e)
  }
}

/** 取消识别 */
const handleCancel = async () => {
  isDismissing.value = true
  try {
    await cancelRecording()
  } catch (e) {
    isDismissing.value = false
    console.error('取消录音失败:', e)
  }
}
</script>

<template>
  <div v-if="isVisible" class="no-select rounded-2xl shadow-lg px-4 py-3 animate-slide-up w-full max-w-[360px] mx-auto" :class="isDarkMode ? 'glass-dark' : 'glass'">
    <!-- 状态行 -->
    <div class="flex items-center gap-2 min-h-[24px]">
      <!-- 音频可视化器（录音时显示） -->
      <AudioVisualizer v-if="isRecording()" :level="audioLevel" :active="isRecording()" :dark-mode="isDarkMode" :bar-count="5" class="flex-shrink-0" />

      <!-- 处理中指示器 -->
      <div v-else-if="status === 'processing'" class="w-3 h-3 rounded-full bg-yellow-500 animate-pulse flex-shrink-0" />

      <!-- 错误指示器 -->
      <div v-else-if="status === 'error'" class="w-3 h-3 rounded-full bg-red-400 flex-shrink-0" />

      <!-- 状态文字 -->
      <span
        v-if="statusLabel"
        class="text-xs font-medium"
        :class="{
          'text-gray-600': status !== 'error' && !isDarkMode,
          'text-gray-400': status !== 'error' && isDarkMode,
          'text-red-500': status === 'error',
        }"
      >
        {{ statusLabel }}
      </span>

      <!-- 免提模式操作按钮 -->
      <template v-if="isHandsFree && isRecording()">
        <div class="flex-1" />
        <!-- 取消按钮 -->
        <button
          class="w-5 h-5 flex items-center justify-center rounded-full transition-colors flex-shrink-0"
          :class="isDarkMode ? 'hover:bg-white/10 text-gray-400 hover:text-red-400' : 'hover:bg-black/5 text-gray-500 hover:text-red-500'"
          @click="handleCancel"
          title="取消"
        >
          <svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
            <line x1="18" y1="6" x2="6" y2="18" />
            <line x1="6" y1="6" x2="18" y2="18" />
          </svg>
        </button>
        <!-- 确认按钮 -->
        <button
          class="w-5 h-5 flex items-center justify-center rounded-full transition-colors flex-shrink-0"
          :class="isDarkMode ? 'hover:bg-white/10 text-gray-400 hover:text-green-400' : 'hover:bg-black/5 text-gray-500 hover:text-green-500'"
          @click="handleConfirm"
          title="确认"
        >
          <svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
            <polyline points="20 6 9 17 4 12" />
          </svg>
        </button>
      </template>
    </div>

    <!-- 转录文字区域 -->
    <div v-if="hasText() || error" class="mt-1.5 max-h-[100px] overflow-y-auto">
      <!-- 错误信息 -->
      <p v-if="error" class="text-sm text-red-500 font-medium">
        {{ error }}
      </p>

      <!-- 最终文字 -->
      <p v-else-if="finalText" class="text-sm font-semibold text-appear leading-relaxed" :class="isDarkMode ? 'text-gray-50' : 'text-gray-950'">
        {{ finalText }}
      </p>

      <!-- 中间结果（灰色） -->
      <p v-else-if="interimText" class="text-sm leading-relaxed" :class="isDarkMode ? 'text-gray-300' : 'text-gray-700'">
        {{ interimText }}
      </p>
    </div>
  </div>
</template>
