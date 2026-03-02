import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import { resolve } from 'path'

// https://vitejs.dev/config/
export default defineConfig({
  plugins: [vue()],

  // Tauri 开发服务器配置
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },

  // 多入口配置（主窗口 + 浮动窗口）
  build: {
    rollupOptions: {
      input: {
        main: resolve(__dirname, 'index.html'),
        floating: resolve(__dirname, 'floating.html'),
      },
    },
    // Tauri 构建输出目录
    outDir: 'dist',
    emptyOutDir: true,
    // 生产环境关闭 sourcemap 减小体积
    sourcemap: process.env.TAURI_DEBUG === 'true',
    // Tauri 推荐的目标
    target: ['es2021', 'chrome100', 'safari15'],
    minify: !process.env.TAURI_DEBUG ? 'esbuild' : false,
  },

  resolve: {
    alias: {
      '@': resolve(__dirname, 'src'),
    },
  },

  // 环境变量前缀
  envPrefix: ['VITE_', 'TAURI_'],
})
