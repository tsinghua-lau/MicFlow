// 主窗口入口 - 用于设置和状态显示（目前隐藏）
import { createApp } from 'vue'
import { emit } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'
import App from './App.vue'
import './style.css'

createApp(App).mount('#app')

// Tauri 2 在进程重启后有 IPC nonce 竞态：新进程生成新 token，但页面脚本可能在
// Tauri 完成注入前就执行，导致 invoke() 静默失败。
// 使用重试机制确保 notify_main_ready 最终被成功调用。
function notifyReady(retries = 0) {
  invoke('notify_main_ready')
    .then(() => {
      emit('main:ready').catch((e) => console.error('main:ready 发送失败:', e))
    })
    .catch((error) => {
      if (retries < 20) {
        setTimeout(() => notifyReady(retries + 1), 100)
      } else {
        console.error('notify_main_ready 重试超限，放弃:', error)
      }
    })
}

queueMicrotask(() => notifyReady())
