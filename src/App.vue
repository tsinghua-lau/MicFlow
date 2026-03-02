<script setup lang="ts">
import { ref, onMounted, watch, computed } from 'vue'
import { getSettings, saveSettings, setTrayVisible, setTitlebarColor, testAsrConnection, getAutostart, setAutostart, emitThemeChange } from '@/lib/tauri-events'
import type { AppSettings, HotkeyConfig } from '@/types/asr'
import { hotkeyToString, defaultHotkeyConfig } from '@/types/asr'
import HotkeyRecorder from '@/components/HotkeyRecorder.vue'

// 当前选中的菜单
type Section = 'general' | 'api' | 'about'
const activeSection = ref<Section>('general')

const appId = ref('')
const accessToken = ref('')
const resourceId = ref('volc.bigasr.sauc.duration')
const showTrayIcon = ref(true)
const darkMode = ref(true)
const autostart = ref(false)
const hotkey = ref<HotkeyConfig>(defaultHotkeyConfig())
const handsFreeHotkey = ref<HotkeyConfig | null>(null)
const hotkeyConflict = ref(false)
const showPassword = ref(false)

// 是否已完成初始加载（避免加载时触发自动保存）
const loaded = ref(false)

// 连通性测试状态
const testing = ref(false)
const testResult = ref<{ success: boolean; message: string; latency_ms: number | null } | null>(null)

// 主题类名
const themeClass = computed(() => (darkMode.value ? 'theme-dark' : 'theme-light'))

async function handleTestConnection() {
  if (testing.value) return
  testing.value = true
  testResult.value = null
  try {
    const result = await testAsrConnection(appId.value, accessToken.value, resourceId.value)
    testResult.value = result
    setTimeout(() => {
      testResult.value = null
    }, 4000)
  } catch (e) {
    testResult.value = { success: false, message: '测试请求失败: ' + e, latency_ms: null }
    setTimeout(() => {
      testResult.value = null
    }, 4000)
  } finally {
    testing.value = false
  }
}

// 应用主题到 html 元素和标题栏
function applyTheme(isDark: boolean) {
  document.documentElement.classList.remove('dark', 'light')
  document.documentElement.classList.add(isDark ? 'dark' : 'light')
  setTitlebarColor(isDark).catch((e) => console.error('设置标题栏颜色失败:', e))
}

watch(darkMode, (isDark) => {
  applyTheme(isDark)
})

onMounted(async () => {
  try {
    const settings: AppSettings = await getSettings()
    appId.value = settings.app_id
    accessToken.value = settings.access_token
    resourceId.value = settings.resource_id || 'volc.bigasr.sauc.duration'
    showTrayIcon.value = settings.show_tray_icon
    darkMode.value = settings.dark_mode ?? true
    hotkey.value = settings.hotkey ?? defaultHotkeyConfig()
    handsFreeHotkey.value = settings.hands_free_hotkey ?? null
    applyTheme(darkMode.value)

    // 获取开机启动状态
    try {
      autostart.value = await getAutostart()
    } catch (e) {
      console.error('获取开机启动状态失败:', e)
    }
  } catch (e) {
    console.error('加载设置失败:', e)
    applyTheme(true)
  }
  loaded.value = true
})

// 自动保存：防抖 500ms
let saveTimer: ReturnType<typeof setTimeout> | null = null

function autoSave() {
  if (!loaded.value) return
  if (saveTimer) clearTimeout(saveTimer)
  saveTimer = setTimeout(async () => {
    try {
      await saveSettings({
        app_id: appId.value,
        access_token: accessToken.value,
        resource_id: resourceId.value,
        show_tray_icon: showTrayIcon.value,
        dark_mode: darkMode.value,
        hotkey: hotkey.value,
        hands_free_hotkey: handsFreeHotkey.value ?? undefined,
      })
    } catch (e) {
      console.error('自动保存失败:', e)
    }
  }, 500)
}

watch([appId, accessToken, resourceId, darkMode, hotkey, handsFreeHotkey], () => {
  // 简单的冲突检测
  if (handsFreeHotkey.value) {
    const pttStr = hotkeyToString(hotkey.value)
    const hfStr = hotkeyToString(handsFreeHotkey.value)
    if (pttStr === hfStr) {
      hotkeyConflict.value = true
      // 如果冲突了，不保存，或者提示用户
      // 这里我们选择不触发自动保存，并显示警告
      return
    }
  }
  hotkeyConflict.value = false
  autoSave()
})

async function handleTrayToggle() {
  showTrayIcon.value = !showTrayIcon.value
  try {
    await setTrayVisible(showTrayIcon.value)
  } catch (e) {
    console.error('切换托盘图标失败:', e)
    showTrayIcon.value = !showTrayIcon.value
  }
  autoSave()
}

function handleThemeToggle() {
  darkMode.value = !darkMode.value
  // 通知其他窗口（如浮动窗口）主题变更
  emitThemeChange(darkMode.value)
}

async function handleAutostartToggle() {
  const newValue = !autostart.value
  try {
    await setAutostart(newValue)
    autostart.value = newValue
  } catch (e) {
    console.error('切换开机启动失败:', e)
  }
}
</script>

<template>
  <div class="app-container" :class="themeClass">
    <!-- 顶部拖拽区域 -->
    <div class="drag-bar" />

    <!-- 主内容区域 -->
    <div class="main-layout">
      <!-- 左侧边栏 -->
      <aside class="sidebar">
        <h2 class="sidebar-title">设置</h2>
        <nav class="nav-menu">
          <button class="nav-item" :class="{ active: activeSection === 'general' }" @click="activeSection = 'general'">
            <svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <circle cx="12" cy="12" r="3" />
              <path
                d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"
              />
            </svg>
            <span>通用</span>
          </button>
          <button class="nav-item" :class="{ active: activeSection === 'api' }" @click="activeSection = 'api'">
            <svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M12 2L2 7l10 5 10-5-10-5z" />
              <path d="M2 17l10 5 10-5" />
              <path d="M2 12l10 5 10-5" />
            </svg>
            <span>API 配置</span>
          </button>
          <button class="nav-item" :class="{ active: activeSection === 'about' }" @click="activeSection = 'about'">
            <svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <circle cx="12" cy="12" r="10" />
              <line x1="12" y1="16" x2="12" y2="12" />
              <line x1="12" y1="8" x2="12.01" y2="8" />
            </svg>
            <span>关于</span>
          </button>
        </nav>
      </aside>

      <!-- 右侧内容区域 -->
      <main class="content">
        <!-- 通用设置 -->
        <template v-if="activeSection === 'general'">
          <h1 class="content-title">通用设置</h1>

          <!-- 快捷键 -->
          <section class="section">
            <h3 class="section-title">快捷键</h3>
            
            <div class="hotkey-group">
              <label class="hotkey-label">按住说话</label>
              <HotkeyRecorder v-model="hotkey" :dark-mode="darkMode" />
            </div>
            <p class="hint">按住 <kbd>{{ hotkeyToString(hotkey) }}</kbd> 开始录音，松开后自动输入</p>

            <div class="hotkey-group" style="margin-top: 20px;">
              <label class="hotkey-label">免提模式</label>
              <HotkeyRecorder v-model="handsFreeHotkey" :dark-mode="darkMode" placeholder="点击设置" />
            </div>
            <p class="hint" v-if="handsFreeHotkey">
              按下 <kbd>{{ hotkeyToString(handsFreeHotkey) }}</kbd> 开始录音，再次按下停止并输入
            </p>
            <p class="hint" v-else>点击上方设置免提快捷键（按下开启，再次按下停止）</p>

            <transition name="fade">
              <div v-if="hotkeyConflict" class="warning-msg">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                  <path d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z" />
                </svg>
                <span>快捷键冲突：请设置不同的快捷键</span>
              </div>
            </transition>
          </section>

          <!-- 外观设置 -->
          <section class="section">
            <h3 class="section-title">外观</h3>
            <div class="switch-row">
              <span class="switch-label">深色模式</span>
              <button class="switch" :class="{ active: darkMode }" role="switch" :aria-checked="darkMode" @click="handleThemeToggle">
                <span class="switch-thumb" />
              </button>
            </div>
            <div class="switch-row">
              <span class="switch-label">状态栏图标</span>
              <button class="switch" :class="{ active: showTrayIcon }" role="switch" :aria-checked="showTrayIcon" @click="handleTrayToggle">
                <span class="switch-thumb" />
              </button>
            </div>
            <p class="hint">隐藏图标后可点击 Dock 图标重新打开设置</p>
          </section>

          <!-- 启动设置 -->
          <section class="section">
            <h3 class="section-title">启动</h3>
            <div class="switch-row">
              <span class="switch-label">开机启动</span>
              <button class="switch" :class="{ active: autostart }" role="switch" :aria-checked="autostart" @click="handleAutostartToggle">
                <span class="switch-thumb" />
              </button>
            </div>
            <p class="hint">开启后，电脑启动时 MicFlow 将自动运行</p>
          </section>
        </template>

        <!-- API 配置 -->
        <template v-if="activeSection === 'api'">
          <div style="display: flex; align-items: center; gap: 8px">
            <h1 class="content-title">API 配置</h1>
            <h3 class="section-title">火山引擎 ASR</h3>
          </div>

          <section class="section">
            <div class="form-group">
              <label class="form-label" for="app-id">App ID</label>
              <input id="app-id" v-model="appId" type="text" class="form-input" placeholder="输入火山引擎 App ID" />
            </div>

            <div class="form-group">
              <label class="form-label" for="access-token">Access Token</label>
              <div class="input-with-icon">
                <input id="access-token" v-model="accessToken" :type="showPassword ? 'text' : 'password'" class="form-input" placeholder="输入 Access Token" />
                <button type="button" class="eye-btn" @click="showPassword = !showPassword">
                  <svg v-if="showPassword" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
                    <circle cx="12" cy="12" r="3" />
                  </svg>
                  <svg v-else viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path
                      d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24"
                    />
                    <line x1="1" y1="1" x2="23" y2="23" />
                  </svg>
                </button>
              </div>
            </div>

            <div class="form-group">
              <label class="form-label" for="resource-id">Resource ID</label>
              <input id="resource-id" v-model="resourceId" type="text" class="form-input" placeholder="volc.bigasr.sauc.duration" />
            </div>
          </section>

          <!-- 测试连接 -->
          <section class="section">
            <h3 class="section-title">连接测试</h3>
            <div class="test-row">
              <button class="test-btn" :disabled="testing" @click="handleTestConnection">
                <svg v-if="!testing" class="btn-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                  <path d="M9 3h6v7l5 8a2 2 0 0 1-1.7 3H5.7A2 2 0 0 1 4 18l5-8V3z" />
                  <path d="M9 3h6" />
                </svg>
                <svg v-else class="btn-icon spinning" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                  <path d="M21 12a9 9 0 1 1-6.219-8.56" />
                </svg>
                <span>{{ testing ? '测试中...' : '测试连接' }}</span>
              </button>
              <transition name="fade">
                <div v-if="testResult" class="test-result" :class="testResult.success ? 'success' : 'error'">
                  <span class="result-dot" />
                  <span>{{ testResult.message }}</span>
                  <span v-if="testResult.latency_ms != null" class="result-latency">{{ testResult.latency_ms }}ms</span>
                </div>
              </transition>
            </div>
          </section>
        </template>

        <!-- 关于 -->
        <template v-if="activeSection === 'about'">
          <h1 class="content-title">关于</h1>

          <section class="section about-header">
            <div class="app-logo">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
                <path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z" />
                <path d="M19 10v2a7 7 0 0 1-14 0v-2" />
                <line x1="12" y1="19" x2="12" y2="22" />
              </svg>
            </div>
            <h2 class="app-name">MicFlow</h2>
            <p class="app-version">版本 0.1.0</p>
          </section>

          <section class="section">
            <h3 class="section-title">简介</h3>
            <p class="about-text">MicFlow 是一款 macOS 全局语音输入工具，支持按住快捷键录音，松开后自动将语音转换为文字并输入到当前应用。</p>
          </section>

          <section class="section">
            <h3 class="section-title">技术</h3>
            <div class="tech-tags">
              <span class="tech-tag">Tauri</span>
              <span class="tech-tag">Vue 3</span>
              <span class="tech-tag">Rust</span>
              <span class="tech-tag">火山引擎 ASR</span>
            </div>
          </section>

          <section class="section">
            <h3 class="section-title">链接</h3>
            <div class="link-list">
              <a href="https://github.com" target="_blank" class="link-item">
                <svg class="link-icon" viewBox="0 0 24 24" fill="currentColor">
                  <path
                    d="M12 0c-6.626 0-12 5.373-12 12 0 5.302 3.438 9.8 8.207 11.387.599.111.793-.261.793-.577v-2.234c-3.338.726-4.033-1.416-4.033-1.416-.546-1.387-1.333-1.756-1.333-1.756-1.089-.745.083-.729.083-.729 1.205.084 1.839 1.237 1.839 1.237 1.07 1.834 2.807 1.304 3.492.997.107-.775.418-1.305.762-1.604-2.665-.305-5.467-1.334-5.467-5.931 0-1.311.469-2.381 1.236-3.221-.124-.303-.535-1.524.117-3.176 0 0 1.008-.322 3.301 1.23.957-.266 1.983-.399 3.003-.404 1.02.005 2.047.138 3.006.404 2.291-1.552 3.297-1.23 3.297-1.23.653 1.653.242 2.874.118 3.176.77.84 1.235 1.911 1.235 3.221 0 4.609-2.807 5.624-5.479 5.921.43.372.823 1.102.823 2.222v3.293c0 .319.192.694.801.576 4.765-1.589 8.199-6.086 8.199-11.386 0-6.627-5.373-12-12-12z"
                  />
                </svg>
                <span>GitHub</span>
              </a>
            </div>
          </section>

          <section class="section">
            <p class="copyright">Made with love</p>
          </section>
        </template>
      </main>
    </div>
  </div>
</template>

<style scoped>
/* ==================== 基础布局 ==================== */
.app-container {
  min-height: 100vh;
  font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
  overflow: hidden;
  transition: background-color 0.3s ease, color 0.3s ease;
  position: relative;
}

.drag-bar {
  position: absolute;
  top: 0;
  left: 0;
  width: 100%;
  height: 32px; /* Slightly increase height to ensure it covers the traffic lights */
  z-index: 9999;
  -webkit-app-region: drag;
}

.main-layout {
  display: flex;
  min-height: 100vh;
  padding-top: 28px;
}
.sidebar {
  height: 440px;
}

/* ==================== 深色主题 (纯黑) ==================== */
.theme-dark {
  background: #000000;
  color: #e4e4e7;
}

.theme-dark .sidebar {
  background-color: #181818;
}

.theme-dark .sidebar-title {
  color: #71717a;
}

.theme-dark .nav-item {
  color: #a1a1aa;
}

.theme-dark .nav-item:hover {
  background: #1a1a1a;
  color: #d4d4d8;
}

.theme-dark .nav-item.active {
  background: #1f1f1f;
  color: #a78bfa;
}

.theme-dark .content-title {
  color: #fafafa;
}

.theme-dark .section-title {
  color: #71717a;
}

.theme-dark .form-label {
  color: #a1a1aa;
}

.theme-dark .form-input {
  background: #0a0a0a;
  border-color: #27272a;
  color: #fafafa;
}

.theme-dark .form-input::placeholder {
  color: #52525b;
}

.theme-dark .form-input:focus {
  border-color: #a78bfa;
  background: #0f0f0f;
  box-shadow: 0 0 0 3px rgba(167, 139, 250, 0.1);
}

.theme-dark .eye-btn {
  color: #52525b;
}

.theme-dark .eye-btn:hover {
  color: #a78bfa;
  background: rgba(167, 139, 250, 0.1);
}

.theme-dark .switch-row {
  border-bottom-color: #1f1f1f;
}

.theme-dark .switch-label {
  color: #d4d4d8;
}

.theme-dark .switch {
  background: #27272a;
}

.theme-dark .switch.active {
  background: #d4d4d8;
}

.theme-dark .test-btn {
  background: #1f1f1f;
  border: 1px solid #27272a;
  color: #d4d4d8;
}

.theme-dark .test-btn:hover:not(:disabled) {
  background: #27272a;
  border-color: #3f3f46;
}

.theme-dark .hint {
  color: #52525b;
}

.theme-dark .hint kbd {
  background: #1f1f1f;
  border-color: #27272a;
  color: #a78bfa;
}

/* ==================== 浅色主题 (明亮) ==================== */
.theme-light {
  background: #ffffff;
  color: #18181b;
}

.theme-light .sidebar {
  background: #f4f4f4;
}

.theme-light .sidebar-title {
  color: #71717a;
}

.theme-light .nav-item {
  color: #52525b;
}

.theme-light .nav-item:hover {
  background: #e8e7eb;
  color: #18181b;
}

.theme-light .nav-item.active {
  background: #e8e7eb;
  color: #7c3aed;
}

.theme-light .content-title {
  color: #18181b;
}

.theme-light .section-title {
  color: #71717a;
}

.theme-light .form-label {
  color: #3f3f46;
}

.theme-light .form-input {
  background: #fafafa;
  border-color: #e4e4e7;
  color: #18181b;
}

.theme-light .form-input::placeholder {
  color: #a1a1aa;
}

.theme-light .form-input:focus {
  border-color: #8b5cf6;
  background: #ffffff;
  box-shadow: 0 0 0 3px rgba(139, 92, 246, 0.1);
}

.theme-light .eye-btn {
  color: #a1a1aa;
}

.theme-light .eye-btn:hover {
  color: #7c3aed;
  background: rgba(124, 58, 237, 0.1);
}

.theme-light .switch-row {
  border-bottom-color: #e4e4e7;
}

.theme-light .switch-label {
  color: #3f3f46;
}

.theme-light .switch {
  background: #d4d4d8;
}

.theme-light .switch.active {
  background: #d4d4d8;
}

.theme-light .test-btn {
  background: #f4f4f5;
  border: 1px solid #e4e4e7;
  color: #3f3f46;
}

.theme-light .test-btn:hover:not(:disabled) {
  background: #e4e4e7;
  border-color: #d4d4d8;
}

.theme-light .hint {
  color: #71717a;
}

.theme-light .hint kbd {
  background: #f4f4f5;
  border-color: #e4e4e7;
  color: #7c3aed;
}

/* ==================== 通用组件样式 ==================== */

/* 侧边栏 */
.sidebar {
  width: 180px;
  padding: 24px 16px;
  flex-shrink: 0;
  transition: background-color 0.3s ease, border-color 0.3s ease;
  margin-left: 15px;
  border-radius: 10px;
}

.sidebar-title {
  font-size: 12px;
  font-weight: 600;
  margin: 0 0 16px 8px;
  text-transform: uppercase;
  letter-spacing: 0.5px;
  transition: color 0.3s ease;
}

.nav-menu {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 10px 12px;
  border: none;
  border-radius: 8px;
  border-left: 2px solid transparent;
  background: transparent;
  font-size: 14px;
  font-weight: 500;
  cursor: pointer;
  transition: all 0.2s ease;
  text-align: left;
}

.nav-icon {
  width: 18px;
  height: 18px;
  flex-shrink: 0;
}

/* 内容区域 */
.content {
  flex: 1;
  padding: 24px 32px;
  overflow-y: auto;
  max-height: calc(100vh - 28px);
}

/* 滚动条 - 深色主题 */
.theme-dark .content::-webkit-scrollbar {
  width: 6px;
}

.theme-dark .content::-webkit-scrollbar-track {
  background: transparent;
}

.theme-dark .content::-webkit-scrollbar-thumb {
  background: #27272a;
  border-radius: 3px;
}

.theme-dark .content::-webkit-scrollbar-thumb:hover {
  background: #3f3f46;
}

/* 滚动条 - 浅色主题 */
.theme-light .content::-webkit-scrollbar {
  width: 6px;
}

.theme-light .content::-webkit-scrollbar-track {
  background: transparent;
}

.theme-light .content::-webkit-scrollbar-thumb {
  background: #d4d4d8;
  border-radius: 3px;
}

.theme-light .content::-webkit-scrollbar-thumb:hover {
  background: #a1a1aa;
}

.content-title {
  font-size: 24px;
  font-weight: 700;
  margin: 0 0 24px 0;
  transition: color 0.3s ease;
}

/* 区块 */
.section {
  margin-bottom: 28px;
}

.section-title {
  font-size: 12px;
  font-weight: 600;
  margin: 0 0 14px 0;
  text-transform: uppercase;
  letter-spacing: 0.3px;
  transition: color 0.3s ease;
}

/* 表单 */
.form-group {
  margin-bottom: 16px;
}

.form-label {
  display: block;
  font-size: 13px;
  font-weight: 800;
  margin-bottom: 6px;
  transition: color 0.3s ease;
}

.form-input {
  width: 100%;
  padding: 12px 14px;
  border: 1px solid;
  border-radius: 10px;
  font-size: 14px;
  outline: none;
  transition: all 0.2s ease;
  box-sizing: border-box;
}

/* 密码输入框 */
.input-with-icon {
  position: relative;
}

.input-with-icon .form-input {
  padding-right: 44px;
}

.eye-btn {
  position: absolute;
  right: 10px;
  top: 50%;
  transform: translateY(-50%);
  width: 28px;
  height: 28px;
  padding: 0;
  border: none;
  background: transparent;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 6px;
  transition: all 0.2s ease;
}

.eye-btn svg {
  width: 18px;
  height: 18px;
}

/* 开关 */
.switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 0;
  border-bottom: 1px solid;
  transition: border-color 0.3s ease;
}

.switch-row:last-of-type {
  border-bottom: none;
}

.switch-label {
  font-size: 14px;
  transition: color 0.3s ease;
}

.switch {
  position: relative;
  width: 48px;
  height: 26px;
  border-radius: 13px;
  border: none;
  cursor: pointer;
  transition: all 0.2s ease;
  padding: 0;
  flex-shrink: 0;
}

.switch-thumb {
  position: absolute;
  top: 3px;
  left: 3px;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: #ffffff;
  box-shadow: 0 2px 4px rgba(0, 0, 0, 0.2);
  transition: transform 0.2s ease;
}

.switch.active .switch-thumb {
  transform: translateX(22px);
}

/* 测试连接行 */
.test-row {
  display: flex;
  align-items: center;
  gap: 12px;
}

/* 测试按钮 */
.test-btn {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 10px 18px;
  border-radius: 8px;
  font-size: 14px;
  font-weight: 500;
  cursor: pointer;
  transition: all 0.2s ease;
  flex-shrink: 0;
}

.test-btn:hover:not(:disabled) {
  transform: translateY(-1px);
}

.test-btn:active:not(:disabled) {
  transform: translateY(0);
}

.test-btn:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.btn-icon {
  width: 18px;
  height: 18px;
}

.spinning {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}

/* 测试结果 */
.test-result {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 8px 12px;
  border-radius: 6px;
  font-size: 10px;
}

.test-result.success {
  background: rgba(34, 197, 94, 0.15);
  color: #22c55e;
}

.test-result.error {
  background: rgba(239, 68, 68, 0.15);
  color: #ef4444;
}

.result-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex-shrink: 0;
}

.test-result.success .result-dot {
  background: #22c55e;
}

.test-result.error .result-dot {
  background: #ef4444;
}

.result-latency {
  margin-left: auto;
  opacity: 0.8;
  font-variant-numeric: tabular-nums;
}

.hotkey-group {
  margin-bottom: 8px;
}

.hotkey-label {
  display: block;
  font-size: 13px;
  font-weight: 600;
  margin-bottom: 8px;
  opacity: 0.9;
}

.warning-msg {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 12px;
  padding: 10px 14px;
  border-radius: 8px;
  font-size: 13px;
  background: rgba(239, 68, 68, 0.1);
  color: #ef4444;
  border: 1px solid rgba(239, 68, 68, 0.2);
}

.warning-msg svg {
  width: 18px;
  height: 18px;
  flex-shrink: 0;
}

/* 提示文字 */
.hint {
  margin-top: 10px;
  font-size: 12px;
  line-height: 1.5;
  transition: color 0.3s ease;
}

.hint kbd {
  display: inline-block;
  padding: 2px 6px;
  border: 1px solid;
  border-radius: 4px;
  font-family: ui-monospace, monospace;
  font-size: 11px;
  transition: all 0.3s ease;
}

/* 过渡动画 */
.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.3s ease;
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}

/* ==================== 关于页面 ==================== */
.about-header {
  text-align: center;
  padding: 20px 0;
}

.app-logo {
  width: 64px;
  height: 64px;
  margin: 0 auto 16px;
  padding: 14px;
  border-radius: 16px;
  display: flex;
  align-items: center;
  justify-content: center;
}

.app-logo svg {
  width: 100%;
  height: 100%;
}

.theme-dark .app-logo {
  background: linear-gradient(135deg, #7c3aed, #8b5cf6);
  color: #ffffff;
}

.theme-light .app-logo {
  background: linear-gradient(135deg, #7c3aed, #8b5cf6);
  color: #ffffff;
}

.app-name {
  font-size: 22px;
  font-weight: 700;
  margin: 0 0 4px 0;
}

.theme-dark .app-name {
  color: #fafafa;
}

.theme-light .app-name {
  color: #18181b;
}

.app-version {
  font-size: 13px;
  margin: 0;
}

.theme-dark .app-version {
  color: #71717a;
}

.theme-light .app-version {
  color: #a1a1aa;
}

.about-text {
  font-size: 14px;
  line-height: 1.7;
  margin: 0;
}

.theme-dark .about-text {
  color: #a1a1aa;
}

.theme-light .about-text {
  color: #52525b;
}

.tech-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.tech-tag {
  padding: 6px 12px;
  border-radius: 6px;
  font-size: 12px;
  font-weight: 500;
}

.theme-dark .tech-tag {
  background: #1f1f1f;
  color: #a78bfa;
}

.theme-light .tech-tag {
  background: #f4f4f5;
  color: #7c3aed;
}

.link-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.link-item {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 14px;
  border-radius: 8px;
  text-decoration: none;
  font-size: 14px;
  transition: all 0.2s ease;
}

.theme-dark .link-item {
  background: #0f0f0f;
  color: #d4d4d8;
}

.theme-dark .link-item:hover {
  background: #1f1f1f;
  color: #a78bfa;
}

.theme-light .link-item {
  background: #fafafa;
  color: #3f3f46;
}

.theme-light .link-item:hover {
  background: #f4f4f5;
  color: #7c3aed;
}

.link-icon {
  width: 18px;
  height: 18px;
  flex-shrink: 0;
}

.copyright {
  text-align: center;
  font-size: 12px;
  margin: 0;
}

.theme-dark .copyright {
  color: #52525b;
}

.theme-light .copyright {
  color: #a1a1aa;
}
</style>

<style>
/* 全局拖拽区域样式 */
[data-tauri-drag-region] {
  -webkit-app-region: drag;
  user-select: none;
}
</style>
