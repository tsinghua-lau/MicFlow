// 热键事件 composable - 监听后端热键按下/松开

import { ref, onMounted, onUnmounted } from 'vue'
import { onHotkeyPressed, onHotkeyReleased } from '@/lib/tauri-events'
import type { UnlistenFn } from '@tauri-apps/api/event'

export function useHotkey() {
  const isPressed = ref(false)

  const unlisteners: UnlistenFn[] = []

  onMounted(async () => {
    unlisteners.push(
      await onHotkeyPressed((_mode) => {
        isPressed.value = true
      })
    )

    unlisteners.push(
      await onHotkeyReleased(() => {
        isPressed.value = false
      })
    )
  })

  onUnmounted(() => {
    unlisteners.forEach((unlisten) => unlisten())
  })

  return {
    isPressed,
  }
}
