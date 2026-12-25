<script setup lang="ts">
import { useUsageStatsWindow, type UsageWindowDirection } from '../composables/useUsageStatsWindow'
import AppIcon from './AppIcon.vue'

defineProps<{
  refreshing: boolean
  updatedLabel: string
  appearanceError: string
}>()
const emit = defineEmits<{ refresh: [] }>()
const { actionError, perform } = useUsageStatsWindow()

const directions: UsageWindowDirection[] = ['north', 'south', 'east', 'west', 'northEast', 'northWest', 'southEast', 'southWest']
const noDrag = 'button, a, input, select, textarea, [data-no-drag]'

function startDrag(event: PointerEvent) {
  if (event.button !== 0 || event.detail > 1) return
  if ((event.target as Element).closest(noDrag)) return
  void perform('drag')
}

function toggleMaximize(event: MouseEvent) {
  if ((event.target as Element).closest(noDrag)) return
  void perform('toggleMaximize')
}

function startResize(event: PointerEvent, direction: UsageWindowDirection) {
  if (event.button !== 0) return
  event.preventDefault()
  void perform('resize', direction)
}
</script>

<template>
  <header class="usage-titlebar" @pointerdown="startDrag" @dblclick="toggleMaximize">
    <span class="usage-titlebar-mark" aria-hidden="true"><AppIcon name="chart" :size="17" /></span>
    <h1 class="usage-titlebar-heading">模型调用统计</h1>
    <span class="usage-titlebar-status" :class="{ syncing: refreshing }" role="status" aria-live="polite">{{ refreshing ? '正在同步' : updatedLabel }}</span>
    <div class="usage-titlebar-actions" data-no-drag>
      <button class="usage-stats-refresh usage-titlebar-button" type="button" :class="{ spinning: refreshing }" :aria-disabled="refreshing" :aria-busy="refreshing" :aria-label="refreshing ? '正在刷新模型调用统计' : '刷新模型调用统计'" title="刷新模型调用统计" @click="emit('refresh')">
        <AppIcon name="refresh" :size="15" /><span class="sr-only">{{ refreshing ? '正在刷新模型调用统计' : '刷新模型调用统计' }}</span>
      </button>
      <button class="usage-titlebar-button usage-titlebar-close" type="button" aria-label="关闭统计窗口" title="关闭" @click="void perform('close')"><AppIcon name="close" :size="16" /></button>
    </div>
    <p v-if="actionError || appearanceError" class="usage-window-error" role="alert">{{ actionError || appearanceError }}</p>
  </header>
  <span v-for="direction in directions" :key="direction" class="usage-resize-handle" :class="`resize-${direction}`" :data-resize-direction="direction" aria-hidden="true" @pointerdown="startResize($event, direction)" />
</template>

<style scoped>
.usage-titlebar { position: relative; z-index: 40; display: flex; align-items: center; gap: 9px; flex-shrink: 0; min-height: 60px; padding: 0 9px 0 16px; border-bottom: 1px solid var(--surface-line); background: linear-gradient(90deg, var(--surface-bg), color-mix(in srgb, var(--surface-bg) 88%, var(--surface-raised)) 55%, var(--surface-bg)); user-select: none; cursor: default; }
.usage-titlebar-mark { display: grid; place-items: center; width: 24px; height: 24px; flex-shrink: 0; border-radius: 7px; color: var(--quota-five-hour); background: var(--surface-selected); border: 1px solid var(--surface-line); }
.usage-titlebar-heading { min-width: 0; flex-shrink: 1; font-size: var(--usage-font-title); font-weight: 650; line-height: 1.15; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.usage-titlebar-status { display: inline-flex; align-items: center; flex-shrink: 1; min-width: 0; max-width: 190px; padding: 2px 8px; border: 1px solid var(--surface-line); border-radius: 20px; background: var(--surface-inset); color: var(--surface-muted); font-size: var(--usage-font-meta); line-height: 1.5; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.usage-titlebar-status.syncing { color: var(--quota-five-hour); border-color: color-mix(in srgb, var(--quota-five-hour) 28%, transparent); background: color-mix(in srgb, var(--quota-five-hour) 7%, transparent); }
.usage-titlebar-actions { display: flex; align-items: center; gap: 3px; margin-left: auto; flex-shrink: 0; }
.usage-titlebar-button { display: grid; place-items: center; width: 30px; height: 30px; flex-shrink: 0; border-radius: 6px; color: var(--surface-faint); }
.usage-titlebar-button:hover { color: var(--surface-text); background: var(--surface-raised); }
.usage-titlebar-close:hover { color: #fff; background: #c94b4b; }
.usage-stats-refresh[aria-disabled='true'] { opacity: .62; cursor: progress; }
.usage-stats-refresh.spinning svg { animation: usage-title-spin 1s linear infinite; }
.usage-window-error { position: absolute; z-index: 41; top: 100%; left: 0; right: 0; padding: 5px 12px; color: var(--color-danger); background: color-mix(in srgb, var(--surface-bg) 94%, var(--color-danger)); border-bottom: 1px solid color-mix(in srgb, var(--color-danger) 22%, transparent); font-size: var(--usage-font-meta); line-height: 1.5; overflow-wrap: anywhere; }
.usage-resize-handle { position: fixed; z-index: 60; touch-action: none; }
.resize-north, .resize-south { left: 8px; right: 8px; height: 6px; cursor: ns-resize; }
.resize-north { top: 0; }.resize-south { bottom: 0; }
.resize-west, .resize-east { top: 8px; bottom: 8px; width: 6px; cursor: ew-resize; }
.resize-west { left: 0; }.resize-east { right: 0; }
.resize-northWest, .resize-northEast, .resize-southWest, .resize-southEast { width: 12px; height: 12px; }
.resize-northWest { top: 0; left: 0; cursor: nwse-resize; }.resize-northEast { top: 0; right: 0; cursor: nesw-resize; }
.resize-southWest { bottom: 0; left: 0; cursor: nesw-resize; }.resize-southEast { bottom: 0; right: 0; cursor: nwse-resize; }
.sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
@keyframes usage-title-spin { to { transform: rotate(360deg); } }
@media (max-width: 560px) {
  .usage-titlebar { gap: 7px; padding-left: 11px; }
  .usage-titlebar-status { max-width: 110px; }
}
</style>
