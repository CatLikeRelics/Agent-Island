<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { CalendarDay, CalendarModel } from '../utils/usageCharts'
import { formatDateFull } from '../utils/usageCharts'
import { revealHorizontal } from '../utils/reveal'

const props = defineProps<{
  model: CalendarModel
  maxLabel: string
  spanLabel: string
  legendLabel: string
  heatColor?: string
}>()

const root = ref<HTMLElement>()
const scroll = ref<HTMLElement>()
const toneStyle = computed<Record<string, string>>(() => ({ '--usage-heat-tone': props.heatColor ?? 'var(--quota-five-hour)' }))
const recentDateLabel = computed(() => formatDateFull(new Date()))
const activeDate = ref('')
const selected = computed<CalendarDay | null>(() => {
  const flattened = props.model.weeks.flatMap(week => week.days).filter((day): day is CalendarDay => day !== null)
  return flattened.find(day => day.date === activeDate.value) ?? flattened.filter(day => day.sampled).at(-1) ?? flattened.at(-1) ?? null
})
const sampledDays = computed(() => props.model.weeks.flatMap(week => week.days).filter((day): day is CalendarDay => day !== null && day.sampled))
const unsampledCount = computed(() => props.model.weeks.flatMap(week => week.days).filter(day => day !== null && !day.sampled).length)
const gridStyle = computed(() => {
  const columns = Math.max(1, props.model.weeks.length)
  return { gridTemplateColumns: `repeat(${columns}, var(--usage-heat-cell))` }
})
const legendMax = computed(() => props.maxLabel)
let revealTimer: ReturnType<typeof setTimeout> | undefined
let resizeObserver: ResizeObserver | undefined
let lastWidth = 0

function revealActive() {
  const container = scroll.value
  if (!container) return
  const target = root.value?.querySelector<HTMLElement>(`[data-date="${activeDate.value}"]`) ?? null
  revealHorizontal(container, target)
}

function scheduleReveal() {
  clearTimeout(revealTimer)
  revealTimer = setTimeout(revealActive, 0)
}

watch(() => props.model, model => {
  const days = model.weeks.flatMap(week => week.days).filter((day): day is CalendarDay => day !== null)
  const sampled = days.filter(day => day.sampled)
  const meaningful = sampled.filter(day => day.value > 0)
  activeDate.value = meaningful.at(-1)?.date ?? sampled.at(-1)?.date ?? days.at(-1)?.date ?? ''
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

function focusAt(weekIndex: number, dayIndex: number) {
  const week = props.model.weeks[weekIndex]
  const day = week?.days[dayIndex]
  if (!day) return
  activeDate.value = day.date
  const button = root.value?.querySelector<HTMLButtonElement>(`[data-date="${day.date}"]`)
  button?.focus()
}

function onKeydown(event: KeyboardEvent, weekIndex: number, dayIndex: number) {
  const moves: Record<string, [number, number]> = {
    ArrowLeft: [weekIndex - 1, dayIndex], ArrowRight: [weekIndex + 1, dayIndex],
    ArrowUp: [weekIndex, dayIndex - 1], ArrowDown: [weekIndex, dayIndex + 1],
  }
  if (event.key === 'Home') {
    event.preventDefault()
    const first = props.model.weeks.findIndex(week => week.days.some(day => day?.sampled))
    if (first >= 0) focusAt(first, props.model.weeks[first]!.days.findIndex(day => day?.sampled))
    return
  }
  if (event.key === 'End') {
    event.preventDefault()
    for (let week = props.model.weeks.length - 1; week >= 0; week--) {
      const day = [...props.model.weeks[week]!.days].reverse().find(item => item?.sampled)
      if (day) { focusAt(week, props.model.weeks[week]!.days.indexOf(day)); return }
    }
    return
  }
  const move = moves[event.key]
  if (!move) return
  event.preventDefault()
  focusAt(move[0], move[1])
}

function select(day: CalendarDay) { activeDate.value = day.date }
</script>

<template>
  <div ref="root" class="usage-calendar" :style="toneStyle">
    <div ref="scroll" class="usage-calendar-scroll">
      <div class="usage-heatmap" :style="gridStyle" role="grid" :aria-label="`${legendLabel}热力图，${spanLabel}`">
        <template v-for="(week, weekIndex) in model.weeks" :key="week.key">
          <template v-for="(day, dayIndex) in week.days" :key="`${week.key}-${dayIndex}`">
            <span v-if="!day" class="usage-heat-cell is-empty" aria-hidden="true" />
            <button
              v-else
              type="button"
              class="usage-heat-cell"
              :class="[day.sampled ? `level-${day.level}` : 'is-unsampled', { selected: day.date === activeDate }]"
              :data-date="day.date"
              :tabindex="day.date === activeDate ? 0 : -1"
              :aria-label="day.title"
              :title="day.title"
              role="gridcell"
              @focus="select(day)"
              @mouseenter="select(day)"
              @click="select(day)"
              @keydown="onKeydown($event, weekIndex, dayIndex)"
            />
          </template>
        </template>
      </div>
      <div class="usage-heatmap-months" :style="gridStyle" aria-hidden="true">
        <span v-for="month in model.months" :key="month.column" :style="{ gridColumn: month.column + 1 }">{{ month.label }}</span>
      </div>
    </div>
    <div class="usage-chart-legend" aria-hidden="true">
      <span>少</span>
      <i class="level-0" /><i class="level-1" /><i class="level-2" /><i class="level-3" /><i class="level-4" />
      <span>多</span>
      <span class="usage-legend-max">峰值 {{ legendMax }}</span>
      <span v-if="unsampledCount" class="usage-legend-unsampled"><i class="is-unsampled" />未采样 {{ unsampledCount }} 天</span>
    </div>
    <p class="usage-chart-readout" role="status" aria-live="polite">
      <span v-if="selected"><strong>{{ selected.label }}</strong>{{ selected.detail }}</span>
      <span v-else>暂无按日数据 · 最近日期 {{ recentDateLabel }}</span>
      <span class="usage-chart-granularity">本机日 · 近一年</span>
    </p>
    <details class="usage-data-table">
      <summary>查看按日数据（{{ sampledDays.length }} 天已采样）</summary>
      <div class="usage-data-table-scroll">
        <table>
          <caption class="sr-only">{{ legendLabel }}按日数据</caption>
          <thead><tr><th scope="col">日期</th><th scope="col">用量</th></tr></thead>
          <tbody>
            <tr v-for="day in sampledDays" :key="day.date"><th scope="row">{{ day.label }}</th><td>{{ day.detail }}</td></tr>
          </tbody>
        </table>
      </div>
    </details>
  </div>
</template>

<style scoped>
.usage-calendar { --usage-heat-cell: clamp(9px, calc(var(--usage-font-meta) * .95), 11px); min-width: 0; }
.usage-calendar-scroll { overflow-x: auto; padding-bottom: 5px; scroll-padding-inline: 12px; scrollbar-width: thin; scrollbar-color: var(--surface-line) transparent; }
.usage-heatmap { display: grid; grid-template-rows: repeat(7, auto); grid-auto-flow: column; gap: 3px; width: max-content; margin-left: auto; margin-right: auto; }
.usage-heat-cell { width: var(--usage-heat-cell); height: var(--usage-heat-cell); padding: 0; border-radius: 3px; border: 1px solid transparent; background: var(--surface-raised); }
.usage-heat-cell.is-empty { visibility: hidden; }
.usage-heat-cell.is-unsampled { border: 1px dashed color-mix(in srgb, var(--surface-muted) 30%, transparent); background: transparent; }
.usage-heat-cell.level-0 { background: var(--surface-raised); }
.usage-heat-cell.level-1 { background: color-mix(in srgb, var(--usage-heat-tone, var(--quota-five-hour)) 24%, var(--surface-raised)); }
.usage-heat-cell.level-2 { background: color-mix(in srgb, var(--usage-heat-tone, var(--quota-five-hour)) 42%, var(--surface-raised)); }
.usage-heat-cell.level-3 { background: color-mix(in srgb, var(--usage-heat-tone, var(--quota-five-hour)) 63%, var(--surface-raised)); }
.usage-heat-cell.level-4 { background: color-mix(in srgb, var(--usage-heat-tone, var(--quota-five-hour)) 88%, var(--surface-raised)); }
.usage-heat-cell.selected { outline: 1px solid var(--surface-text); outline-offset: 1px; }
.usage-heat-cell:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.usage-heatmap-months { display: grid; gap: 3px; width: max-content; margin: 6px auto 0; color: var(--surface-faint); font-size: var(--usage-font-meta); line-height: 1.3; }
.usage-heatmap-months span { white-space: nowrap; }
.usage-chart-legend { display: flex; align-items: center; flex-wrap: wrap; gap: 4px; margin-top: 10px; color: var(--surface-faint); font-size: var(--usage-font-meta); }
.usage-chart-legend i { width: 9px; height: 9px; border-radius: 2px; background: var(--surface-raised); border: 1px solid var(--surface-line); }
.usage-chart-legend i.level-1 { background: color-mix(in srgb, var(--usage-heat-tone, var(--quota-five-hour)) 24%, var(--surface-raised)); }
.usage-chart-legend i.level-2 { background: color-mix(in srgb, var(--usage-heat-tone, var(--quota-five-hour)) 42%, var(--surface-raised)); }
.usage-chart-legend i.level-3 { background: color-mix(in srgb, var(--usage-heat-tone, var(--quota-five-hour)) 63%, var(--surface-raised)); }
.usage-chart-legend i.level-4 { background: color-mix(in srgb, var(--usage-heat-tone, var(--quota-five-hour)) 88%, var(--surface-raised)); }
.usage-chart-legend i.is-unsampled { background: transparent; border-style: dashed; }
.usage-legend-max, .usage-legend-unsampled { display: inline-flex; align-items: center; gap: 4px; margin-left: 5px; }
.usage-chart-readout { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; flex-wrap: wrap; min-height: 22px; margin-top: 8px; color: var(--surface-muted); font-size: var(--usage-font-meta); line-height: 1.6; }
.usage-chart-readout strong { color: var(--surface-text); font-weight: 550; margin-right: 6px; }
.usage-chart-granularity { color: var(--surface-faint); white-space: nowrap; }
.usage-data-table { margin-top: 8px; color: var(--surface-muted); font-size: var(--usage-font-meta); }
.usage-data-table summary { width: fit-content; cursor: pointer; color: var(--surface-muted); padding: 3px 0; }
.usage-data-table summary:hover { color: var(--surface-text); }
.usage-data-table-scroll { max-height: 190px; overflow: auto; margin-top: 5px; border: 1px solid var(--surface-line); border-radius: 7px; scrollbar-width: thin; }
.usage-data-table table { width: 100%; border-collapse: collapse; }
.usage-data-table th, .usage-data-table td { padding: 5px 8px; border-bottom: 1px solid var(--surface-line); text-align: left; font-weight: 400; }
.usage-data-table thead th { position: sticky; top: 0; background: var(--surface-bg); color: var(--surface-faint); }
.usage-data-table tbody th { color: var(--surface-muted); white-space: nowrap; }
.sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
@media (max-width: 560px) {
  .usage-heatmap-months span:nth-child(even) { display: none; }
}
</style>
