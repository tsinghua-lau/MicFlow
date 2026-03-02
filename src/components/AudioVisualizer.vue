<script setup lang="ts">
/**
 * AudioVisualizer - 音频可视化组件
 *
 * 显示跳动的音频条，根据音量级别动态调整高度
 * 当有声音输入时条形跳动，无声音时保持静止
 */

import { computed } from 'vue'

const props = defineProps<{
  /** 音量级别 (0.0 - 1.0) */
  level: number
  /** 是否激活（正在录音） */
  active: boolean
  /** 深色模式 */
  darkMode?: boolean
  /** 条形数量 */
  barCount?: number
}>()

const barCount = computed(() => props.barCount ?? 5)

/** 生成每个条形的高度，添加随机变化使动画更自然 */
const barHeights = computed(() => {
  const heights: number[] = []
  const baseLevel = props.level

  for (let i = 0; i < barCount.value; i++) {
    if (!props.active || baseLevel < 0.02) {
      // 不活动或静音时，显示最小高度
      heights.push(0.1)
    } else {
      // 根据位置生成不同的高度变化
      // 中间的条形更高，两边的较低
      const centerIndex = (barCount.value - 1) / 2
      const distanceFromCenter = Math.abs(i - centerIndex) / centerIndex
      const positionFactor = 1 - distanceFromCenter * 0.4

      // 添加基于索引的相位偏移，使条形不同步跳动
      const phase = (i / barCount.value) * Math.PI * 2
      const time = Date.now() / 80
      const variation = Math.sin(time + phase) * 0.3 + 0.85

      // 放大音量效果，使跳动更明显
      const amplifiedLevel = Math.min(1, baseLevel * 1.5)

      // 计算最终高度，确保有足够的变化范围
      const height = 0.1 + amplifiedLevel * 0.9 * positionFactor * variation
      heights.push(Math.max(0.1, Math.min(1, height)))
    }
  }

  return heights
})
</script>

<template>
  <div class="audio-visualizer" :class="{ dark: darkMode }">
    <div
      v-for="(height, index) in barHeights"
      :key="index"
      class="bar"
      :style="{
        height: `${height * 100}%`,
      }"
      :class="{ active: active && level > 0.02 }"
    />
  </div>
</template>

<style scoped>
.audio-visualizer {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 3px;
  height: 24px;
  padding: 0 4px;
}

.bar {
  width: 4px;
  min-height: 10%;
  border-radius: 2px;
  transition: height 0.05s ease-out;
}

.dark .bar {
  background: linear-gradient(to top, #667eea, #a855f7);
}

:not(.dark) .bar {
  background: linear-gradient(to top, #667eea, #a855f7);
}

.bar.active {
  animation: glow 0.5s ease-in-out infinite alternate;
}

@keyframes glow {
  from {
    opacity: 0.8;
    filter: brightness(1);
  }
  to {
    opacity: 1;
    filter: brightness(1.2);
  }
}
</style>
