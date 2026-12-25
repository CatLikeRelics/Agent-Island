<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { ChartBar, ChartLegend } from '../utils/usageCharts'
import { revealHorizontal } from '../utils/reveal'

const props = defineProps<{
  items: ChartBar[]
  legend: ChartLegend[]
  granularity: string
  emptyText: string
}>()

const root = ref<HTMLElement>()
const scroll = ref<HTMLElement>()
const activeKey = ref('')
const max = computed(() => Math.max(1, ...props.items.map(item => item.total)))
const selected = computed(() => props.items.find(item => item.key === activeKey.value) ?? props.items.at(-1) ?? null)
const axis = computed(() => props.items.length ? { first: props.items[0]!.label, last: props.items.at(-1)!.label } : null)
let revealTimer: ReturnType<typeof setTimeout> | undefined
let resizeObserver: ResizeObserver | undefined
let lastWidth = 0

function revealActive() {
  const container = scroll.value
  if (!container) return
  const target = root.value?.querySelector<HTMLElement>(`[data-bar-key="${activeKey.value}"]`) ?? null
  revealHorizontal(container, target)
}

function scheduleReveal() {
  clearTimeout(revealTimer)
  revealTimer = setTimeout(revealActive, 0)
}

watch(() => props.items, items => {
  const meaningful = items.filter(item => item.total > 0)
  activeKey.value = meaningful.at(-1)?.key ?? items.at(-1)?.key ?? ''
  void nextTick(scheduleReveal)
}, { immediate: true })

onMounted(() => {
  scheduleReveal()
  window.addEventListener('resize', scheduleReveal)
  if (scroll.value) {
    resizeObserver = new ResizeObserver(() => {
      const width = scroll.value?.clientWidth ?? 0
      if (width === lastWidth) return
      lastWidth = width
      scheduleReveal()
    })
    resizeObserver.observe(scroll.value)
  }
})

onBeforeUnmount(() => {
  clearTimeout(revealTimer)
  window.removeEventListener('resize', scheduleReveal)
  resizeObserver?.disconnect()
})

function height(value: number): string { return `${Math.max(0, Math.min(100, (value / max.value) * 100))}%` }
function select(item: ChartBar) { activeKey.value = item.key }
</script>

<template>
  <div ref="root" class="usage-bar-chart">
    <p v-if="!items.length" class="usage-chart-empty-inline">{{ emptyText }}</p>
    <template v-else>
      <div ref="scroll" class="usage-bar-scroll">
        <div class="usage-bars" role="group" :aria-label="`${granularity}用量柱状图`">
          <button
            v-for="item in items"
            :key="item.key"
            type="button"
            class="usage-bar"
            :class="{ selected: item.key === activeKey, 'is-zero': item.total === 0 }"
            :data-bar-key="item.key"
            :title="item.title"
            :aria-label="item.title"
            @focus="select(item)"
            @mouseenter="select(item)"
            @click="select(item)"
          >
            <span class="usage-bar-stack">
              <span v-for="segment in item.segments" :key="segment.label" class="usage-bar-segment" :style="{ height: height(segment.value), background: segment.color }" />
              <span v-if="item.total === 0" class="usage-bar-zero" />
            </span>
          </button>
        </div>
      </div>
      <div class="usage-bar-axis" aria-hidden="true"><span v-if="axis">{{ axis.first }}</span><span v-if="axis">{{ axis.last }}</span></div>
      <div class="usage-chart-legend" aria-hidden="true">
        <span v-for="entry in legend" :key="entry.label" class="usage-bar-legend"><i :style="{ background: entry.color }" />{{ entry.label }}</span>
      </div>
      <p class="usage-chart-readout" role="status" aria-live="polite">
        <span v-if="selected"><strong>{{ selected.label }}</strong>{{ selected.totalText }}</span>
        <span class="usage-chart-granularity">{{ granularity }}</span>
      </p>
      <details class="usage-data-table">
        <summary>查看{{ granularity }}数据（{{ items.length }} 个周期）</summary>
        <div class="usage-data-table-scroll">
          <table>
            <thead><tr><th scope="col">周期</th><th scope="col">合计</th></tr></thead>
            <tbody><tr v-for="item in items" :key="item.key"><th scope="row">{{ item.label }}</th><td>{{ item.totalText }}</td></tr></tbody>
          </table>
        </div>
      </details>
    </template>
  </div>
</template>

<style scoped>
.usage-bar-chart { min-width: 0; }
.usage-bar-scroll { overflow-x: auto; padding: 4px 1px 0; scroll-padding-inline: 10px; scrollbar-width: thin; scrollbar-color: var(--surface-line) transparent; }
.usage-bars { display: flex; align-items: stretch; gap: 3px; height: 148px; min-width: 100%; }
.usage-bar { flex: 1 1 0; min-width: 6px; max-width: 22px; height: 100%; display: flex; align-items: flex-end; padding: 0; border-radius: 3px; }
.usage-bar:hover, .usage-bar.selected { background: var(--surface-selected); }
.usage-bar:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.usage-bar-stack { display: flex; flex-direction: column; justify-content: flex-end; width: 100%; height: 100%; border-radius: 3px 3px 1px 1px; overflow: hidden; }
.usage-bar-segment { display: block; width: 100%; min-height: 0; }
.usage-bar-zero { display: block; width: 100%; height: 2px; margin-top: -1px; background: var(--surface-muted); opacity: .55; }
.usage-bar.is-zero .usage-bar-stack { justify-content: flex-end; }
.usage-bar-axis { display: flex; justify-content: space-between; gap: 10px; margin-top: 5px; color: var(--surface-faint); font-size: var(--usage-font-meta); font-variant-numeric: tabular-nums; }
.usage-chart-legend { display: flex; align-items: center; flex-wrap: wrap; gap: 10px; margin-top: 9px; color: var(--surface-faint); font-size: var(--usage-font-meta); }
.usage-bar-legend { display: inline-flex; align-items: center; gap: 5px; }
.usage-bar-legend i { width: 8px; height: 8px; border-radius: 2px; }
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
