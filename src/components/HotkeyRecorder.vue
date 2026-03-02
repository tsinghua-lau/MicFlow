<script setup lang="ts">
import { ref, computed, onUnmounted } from 'vue'
import type { HotkeyConfig } from '@/types/asr'
import { hotkeyToString, defaultHotkeyConfig } from '@/types/asr'
import { startHotkeyRecording, stopHotkeyRecording, onHotkeyRecordingUpdate, onHotkeyRecordingComplete } from '@/lib/tauri-events'
import type { UnlistenFn } from '@tauri-apps/api/event'

const props = defineProps<{
  modelValue: HotkeyConfig | null
  darkMode: boolean
  placeholder?: string
}>()

const emit = defineEmits<{
  'update:modelValue': [value: HotkeyConfig | null]
}>()

const recording = ref(false)
const recordingPreview = ref<HotkeyConfig | null>(null)

let unlistenUpdate: UnlistenFn | null = null
let unlistenComplete: UnlistenFn | null = null

const displayText = computed(() => {
  if (recording.value) {
    if (recordingPreview.value && recordingPreview.value.modifiers.length > 0) {
      return hotkeyToString(recordingPreview.value)
    }
    return '请按下快捷键...'
  }
  if (props.modelValue) {
    return hotkeyToString(props.modelValue)
  }
  return props.placeholder || '点击设置快捷键'
})

const displayStyle = computed(() => {
  const dark = props.darkMode
  if (recording.value) {
    return dark
      ? { background: '#0f0f0f', borderColor: '#52525b', color: '#fafafa', boxShadow: '0 0 0 3px rgba(82,82,91,0.2)' }
      : { background: '#ffffff', borderColor: '#a1a1aa', color: '#18181b', boxShadow: '0 0 0 3px rgba(161,161,170,0.15)' }
  }
  return dark ? { background: '#0a0a0a', borderColor: '#27272a', color: '#fafafa' } : { background: '#fafafa', borderColor: '#e4e4e7', color: '#18181b' }
})

const resetStyle = computed(() => {
  return props.darkMode ? { background: '#1f1f1f', borderColor: '#27272a', color: '#71717a' } : { background: '#f4f4f5', borderColor: '#e4e4e7', color: '#71717a' }
})

async function startRecording() {
  recording.value = true
  recordingPreview.value = null

  unlistenUpdate = await onHotkeyRecordingUpdate((config) => {
    recordingPreview.value = config
  })

  unlistenComplete = await onHotkeyRecordingComplete((config) => {
    if (config.modifiers.length > 0) {
      emit('update:modelValue', config)
    }
    cleanupRecording()
  })

  await startHotkeyRecording()
}

function cleanupRecording() {
  recording.value = false
  recordingPreview.value = null

  if (unlistenUpdate) {
    unlistenUpdate()
    unlistenUpdate = null
  }
  if (unlistenComplete) {
    unlistenComplete()
    unlistenComplete = null
  }
}

async function cancelRecording() {
  await stopHotkeyRecording()
  cleanupRecording()
}

async function handleClick() {
  if (recording.value) {
    await cancelRecording()
  } else {
    await startRecording()
  }
}

function handleReset() {
  // 如果有 placeholder（表示是可选的热键），重置为 null；否则重置为默认值
  if (props.placeholder) {
    emit('update:modelValue', null)
  } else {
    emit('update:modelValue', defaultHotkeyConfig())
  }
  if (recording.value) {
    cancelRecording()
  }
}

onUnmounted(() => {
  if (recording.value) {
    cancelRecording()
  }
})
</script>

<template>
  <div class="hotkey-recorder">
    <button type="button" class="hotkey-display" :class="{ recording }" :style="displayStyle" @click="handleClick">
      <span class="hotkey-text">{{ displayText }}</span>
    </button>
    <button v-if="!recording" type="button" class="reset-btn" :style="resetStyle" title="恢复默认" @click="handleReset">
      <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
        <path d="M3 3v5h5" />
      </svg>
    </button>
  </div>
</template>

<style scoped>
.hotkey-recorder {
  display: flex;
  align-items: center;
  gap: 8px;
}

.hotkey-display {
  flex: 1;
  padding: 6px 14px;
  border: 1px solid;
  border-radius: 10px;
  font-size: 14px;
  font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
  cursor: pointer;
  text-align: center;
  outline: none;
  transition: all 0.2s ease;
}

.hotkey-display.recording {
  animation: pulse-glow 1.5s ease-in-out infinite;
}

@keyframes pulse-glow {
  0%,
  100% {
    opacity: 1;
  }
  50% {
    opacity: 0.85;
  }
}

.hotkey-text {
  letter-spacing: 1.5px;
  font-size: 15px;
  font-weight: 500;
}

.reset-btn {
  width: 36px;
  height: 36px;
  padding: 8px;
  border: 1px solid;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  transition: all 0.2s ease;
  flex-shrink: 0;
}

.reset-btn:hover {
  opacity: 0.8;
}

.reset-btn svg {
  width: 16px;
  height: 16px;
}
</style>
