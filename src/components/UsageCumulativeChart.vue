<script setup lang="ts">
import { computed } from 'vue'
import type { CumulativePoint } from '../utils/usageCharts'

const props = defineProps<{
  points: CumulativePoint[]
  totalText: string
  granularity: string
  color: string
  emptyText: string
}>()

const geometry = computed(() => {
  const points = props.points
  if (!points.length) return null
  const max = Math.max(1, ...points.map(point => point.value))
  const last = points.length - 1
  const xy = points.map((point, index) => {
    const x = last === 0 ? 8 : 8 + (index / last) * 584
    const y = 138 - (point.value / max) * 124
    return { x, y }
  })
  const line = xy.map((point, index) => `${index === 0 ? 'M' : 'L'}${point.x.toFixed(2)},${point.y.toFixed(2)}`).join(' ')
  const area = `${line} L${xy.at(-1)!.x.toFixed(2)},144 L${xy[0]!.x.toFixed(2)},144 Z`
  return { line, area, xy }
})
</script>

<template>
  <div class="usage-cumulative">
    <p v-if="!points.length" class="usage-chart-empty-inline">{{ emptyText }}</p>
    <template v-else>
      <div class="usage-cumulative-top">
        <span>累计至今</span>
        <strong>{{ totalText }}</strong>
      </div>
      <svg class="usage-cumulative-svg" viewBox="0 0 600 150" role="img" :aria-label="`${granularity}累计趋势，当前 ${totalText}`">
        <line v-for="y in [20, 58, 96, 134]" :key="y" x1="8" :y1="y" x2="592" :y2="y" class="usage-cumulative-grid" vector-effect="non-scaling-stroke" />
        <path v-if="geometry" :d="geometry.area" class="usage-cumulative-area" :style="{ fill: color }" vector-effect="non-scaling-stroke" />
        <path v-if="geometry" :d="geometry.line" class="usage-cumulative-line" :style="{ stroke: color }" vector-effect="non-scaling-stroke" />
        <circle v-if="geometry" :cx="geometry.xy.at(-1)!.x" :cy="geometry.xy.at(-1)!.y" r="2.6" :style="{ fill: color }" vector-effect="non-scaling-stroke" />
      </svg>
      <div class="usage-bar-axis" aria-hidden="true"><span>{{ points[0]?.label }}</span><span>{{ points.at(-1)?.label }}</span></div>
      <p class="usage-chart-readout" role="status" aria-live="polite"><span><strong>{{ points.at(-1)?.label }}</strong>{{ totalText }}</span><span class="usage-chart-granularity">{{ granularity }}</span></p>
      <details class="usage-data-table">
        <summary>查看累计数据（{{ points.length }} 个周期）</summary>
        <div class="usage-data-table-scroll">
          <table>
            <thead><tr><th scope="col">周期</th><th scope="col">累计</th></tr></thead>
            <tbody><tr v-for="point in points" :key="point.key"><th scope="row">{{ point.label }}</th><td>{{ point.totalText }}</td></tr></tbody>
          </table>
        </div>
      </details>
    </template>
  </div>
</template>

<style scoped>
.usage-cumulative { min-width: 0; }
.usage-cumulative-top { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; color: var(--surface-faint); font-size: var(--usage-font-meta); }
.usage-cumulative-top strong { color: var(--surface-text); font-size: calc(var(--usage-font-title) * 1.15); font-weight: 500; font-variant-numeric: tabular-nums; }
.usage-cumulative-svg { display: block; width: 100%; height: 158px; margin-top: 4px; overflow: visible; }
.usage-cumulative-grid { stroke: var(--surface-line); stroke-width: 1; }
.usage-cumulative-area { opacity: .13; stroke: none; }
.usage-cumulative-line { fill: none; stroke-width: 1.8; }
.usage-bar-axis { display: flex; justify-content: space-between; gap: 10px; color: var(--surface-faint); font-size: var(--usage-font-meta); font-variant-numeric: tabular-nums; }
.usage-chart-readout { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; flex-wrap: wrap; min-height: 22px; margin-top: 8px; color: var(--surface-muted); font-size: var(--usage-font-meta); line-height: 1.6; }
.usage-chart-readout strong { color: var(--surface-text); font-weight: 550; margin-right: 6px; }
.usage-chart-granularity { color: var(--surface-faint); white-space: nowrap; }
.usage-chart-empty-inline { padding: 18px 12px; border: 1px dashed var(--surface-line); border-radius: 8px; color: var(--surface-muted); font-size: var(--usage-font-meta); text-align: center; }
.usage-data-table { margin-top: 8px; color: var(--surface-muted); font-size: var(--usage-font-meta); }
.usage-data-table summary { width: fit-content; cursor: pointer; padding: 3px 0; }
.usage-data-table summary:hover { color: var(--surface-text); }
.usage-data-table-scroll { max-height: 190px; overflow: auto; margin-top: 5px; border: 1px solid var(--surface-line); border-radius: 7px; scrollbar-width: thin; }
.usage-data-table table { width: 100%; border-collapse: collapse; }
.usage-data-table th, .usage-data-table td { padding: 5px 8px; border-bottom: 1px solid var(--surface-line); text-align: left; font-weight: 400; }
.usage-data-table thead th { position: sticky; top: 0; background: var(--surface-bg); color: var(--surface-faint); }
.usage-data-table tbody th { color: var(--surface-muted); white-space: nowrap; }
</style>
