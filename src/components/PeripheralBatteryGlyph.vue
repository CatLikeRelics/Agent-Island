<script setup lang="ts">
import { computed } from 'vue'
import type { BatteryStyle } from '../types/peripherals'

const props = defineProps<{ styleMode: BatteryStyle; percent: number | null; color: string; charging: boolean }>()
const showBolt = computed(() => props.charging === true && props.percent !== null)
const label = computed(() => props.percent === null ? '电量未知' : `${props.percent}%${showBolt.value ? '，充电中' : ''}`)
const segments = [0, 1, 2]
// Same centered outline as TaskbarOverlay.DrawBolt, independent of the installed fonts.
const bolt = 'M3 -6 -4.5 1.25H-1L-3 6 4.5 -1.25H1Z'
</script>

<template>
  <span v-if="styleMode === 'percentage'" class="battery-percent" role="img" :aria-label="label">
    <svg viewBox="0 0 24 16" width="21" height="14" aria-hidden="true">
      <rect x="1.25" y="2" width="19" height="12" rx="3.25" fill="none" :stroke="color" stroke-width="1.4" />
      <path d="M22.75 6v4" :stroke="color" stroke-width="1.4" stroke-linecap="round" />
      <rect x="3.25" y="4" :width="15 * (percent ?? 0) / 100" height="8" rx="1.75" :fill="color" />
      <path v-if="showBolt" class="battery-bolt" :d="bolt" transform="translate(10.75 8) scale(.8)" />
    </svg>
    <span :style="{ color: percent === null ? undefined : color }">{{ percent === null ? '—' : percent + '%' }}</span>
  </span>
  <svg v-else viewBox="0 0 32 32" width="31" height="31" role="img" :aria-label="label" class="battery-ring">
    <template v-if="styleMode === 'segmented'">
      <g v-for="segment in segments" :key="segment" :transform="'rotate(' + (-86 + 120 * segment) + ' 16 16)'">
        <circle cx="16" cy="16" r="13" pathLength="360" fill="none" class="battery-track" stroke-width="2.8" stroke-dasharray="112 248" />
        <circle v-if="(percent ?? 0) * 3 > segment * 100" cx="16" cy="16" r="13" pathLength="360" fill="none" :stroke="color" stroke-width="2.8"
          :stroke-dasharray="(1.12 * Math.min(100, (percent ?? 0) * 3 - segment * 100)) + ' 360'" />
      </g>
    </template>
    <template v-else>
      <circle cx="16" cy="16" r="13" pathLength="100" fill="none" class="battery-track" stroke-width="2.8" />
      <circle v-if="percent" cx="16" cy="16" r="13" pathLength="100" fill="none" :stroke="color" stroke-width="2.8" stroke-linecap="round"
        :stroke-dasharray="percent + ' 100'" transform="rotate(-90 16 16)" />
    </template>
    <text x="16" y="16" text-anchor="middle" dominant-baseline="central" :fill="percent === null ? 'currentColor' : color" font-size="11" font-weight="600">{{ percent ?? '—' }}</text>
    <path v-if="showBolt" class="battery-bolt" :d="bolt" transform="translate(26 25)" />
  </svg>
</template>

<style scoped>
.battery-percent { display: inline-flex; align-items: center; gap: var(--space-xs); font-variant-numeric: tabular-nums; white-space: nowrap; }
.battery-ring { flex: none; }
.battery-track { stroke: var(--ring-track); }
.battery-bolt { fill: var(--surface-text); stroke: light-dark(var(--page-text), var(--page-bg)); stroke-width: 2; stroke-linejoin: round; paint-order: stroke fill; }
</style>
