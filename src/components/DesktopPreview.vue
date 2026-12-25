<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { usePreviewStore } from '../stores/preview'
import { clampPoint, DEFAULT_METRICS, detailPoint, dockPoint, expandedDockPoint, expandedPanelSize, nearestEdge, pillSize, readLayoutMetrics, withMailNotification } from '../utils/geometry'
import { useMailStore } from '../stores/mail'
import { useDetailInteraction } from '../composables/useDetailInteraction'
import { useDockExpansion } from '../composables/useDockExpansion'
import type { DockEdge, Point, Size } from '../types/quota'
import AppIcon from './AppIcon.vue'
import FloatingPill from './FloatingPill.vue'
import DockedQuotaPanel from './DockedQuotaPanel.vue'
import QuotaDetailPanel from './QuotaDetailPanel.vue'

const store = usePreviewStore()
const mail = useMailStore()
const stage = ref<HTMLElement>()
const pillHost = ref<HTMLElement>()
const panel = ref<HTMLElement>()
const bounds = ref<Size>({ width: 850, height: 620 })
const baseMetrics = ref(DEFAULT_METRICS)
const metrics = computed(() => withMailNotification(baseMetrics.value, mail.hasUnread))
// This always stores the compact capsule's anchor, never the expanded panel position.
const position = ref<Point>({ x: 325, y: 52 })
const panelSize = ref<Size>({ width: 400, height: 484 })
const dragging = ref(false)
const pointerActive = ref(false)
const keyboardFocus = ref(false)
const protectedInteraction = computed(() => store.settingsOpen || keyboardFocus.value || mail.dialogOpen || store.displayEditorOpen || store.navigationHoldPoint !== null)
const detailInteraction = useDetailInteraction(store, pointerActive, protectedInteraction)
const isDocked = computed(() => store.dockEdge !== 'none')
const dockedExpanded = computed(() => isDocked.value && store.detailOpen && !dragging.value)
const compactSize = computed(() => pillSize(store.dockEdge, metrics.value))
const expandedSize = computed(() => expandedPanelSize(store.dockEdge, bounds.value, metrics.value))
const expandedPosition = computed(() => expandedDockPoint(store.dockEdge, position.value, bounds.value, expandedSize.value, compactSize.value))
const displaySize = computed(() => dockedExpanded.value ? expandedSize.value : compactSize.value)
const displayPosition = computed(() => dockedExpanded.value
  ? expandedPosition.value
  : position.value)
const dockMotion = useDockExpansion({
  host: pillHost, stage, expanded: dockedExpanded, edge: computed(() => store.dockEdge), disabled: dragging,
  compactRect: computed(() => ({ ...position.value, ...compactSize.value })),
  expandedRect: computed(() => ({ ...expandedPosition.value, ...expandedSize.value })),
})
const floatingPanelVisible = computed(() => !dragging.value && (store.settingsOpen || (!isDocked.value && store.detailOpen)))
const detailAnchor = computed(() => store.settingsOpen && dockedExpanded.value ? displayPosition.value : position.value)
const detailAnchorSize = computed(() => store.settingsOpen && dockedExpanded.value ? displaySize.value : compactSize.value)
const detailMaxHeight = computed(() => {
  if (store.dockEdge === 'left' || store.dockEdge === 'right') return bounds.value.height - 28
  const below = bounds.value.height - detailAnchor.value.y - detailAnchorSize.value.height - 2 * metrics.value.gap
  const above = detailAnchor.value.y - 2 * metrics.value.gap
  return Math.max(120, Math.min(bounds.value.height - 28, Math.max(below, above)))
})
const detailPosition = computed(() => detailPoint(detailAnchor.value, store.dockEdge, bounds.value, panelSize.value, detailAnchorSize.value, metrics.value.gap))
const edgeLabel = computed(() => ({ none: '自由悬浮', top: '顶部吸附', left: '左侧吸附', right: '右侧吸附' })[store.dockEdge])
let drag: {
  pointerId: number; source: 'pill' | 'expanded'; start: Point; grab: Point
  original: Point; originalSize: Size; originalEdge: DockEdge; wasOpen: boolean; target: HTMLElement
} | null = null
let stageObserver: ResizeObserver | undefined
let panelObserver: ResizeObserver | undefined
let hostObserver: ResizeObserver | undefined
let initialized = false
let keyboardInput = false
let restoreFocusAfterCollapse = false

function restoreCapsuleFocus() {
  if (!restoreFocusAfterCollapse || store.detailOpen || dragging.value) return
  restoreFocusAfterCollapse = false
  nextTick(() => pillHost.value?.querySelector<HTMLElement>('.floating-pill')?.focus())
}

watch(dockMotion.isAnimating, animating => {
  if (!animating) restoreCapsuleFocus()
}, { flush: 'post' })

function syncMetrics() {
  if (!stage.value) return
  const next = readLayoutMetrics(getComputedStyle(stage.value))
  if (JSON.stringify(next) !== JSON.stringify(baseMetrics.value)) baseMetrics.value = next
}

function defaultPosition() {
  const size = compactSize.value
  position.value = dockPoint(store.dockEdge, {
    x: (bounds.value.width - size.width) / 2,
    y: store.dockEdge === 'left' || store.dockEdge === 'right' ? (bounds.value.height - size.height) / 2 : 52,
  }, bounds.value, size)
}

watch(() => store.dockEdge, () => {
  if (!drag) defaultPosition()
  if (store.activeTab === 'settings' && store.detailOpen) store.settingsOpen = true
}, { flush: 'sync' })
watch(() => store.layoutVersion, defaultPosition)
watch(compactSize, (size, previous) => {
  if (drag) return
  position.value = dockPoint(store.dockEdge, { x: position.value.x + (previous.width - size.width) / 2, y: position.value.y + (previous.height - size.height) / 2 }, bounds.value, size)
}, { flush: 'sync' })

function startDrag(event: PointerEvent, source: 'pill' | 'expanded' = 'pill') {
  if (event.button !== 0 || !stage.value || !pillHost.value) return
  const target = event.target as Element
  if (source === 'expanded' && target.closest('button, input, select, a, [role="switch"]')) return
  if (source === 'pill' && !target.closest('.floating-pill')) return
  dockMotion.finish()
  const hostRect = pillHost.value.getBoundingClientRect()
  pointerActive.value = true
  drag = {
    pointerId: event.pointerId, source,
    start: { x: event.clientX, y: event.clientY },
    grab: { x: event.clientX - hostRect.left, y: event.clientY - hostRect.top },
    original: { ...position.value },
    originalSize: { width: hostRect.width, height: hostRect.height },
    originalEdge: store.dockEdge, wasOpen: store.detailOpen, target: pillHost.value,
  }
  pillHost.value.setPointerCapture(event.pointerId)
}

function moveDrag(event: PointerEvent) {
  if (!drag || event.pointerId !== drag.pointerId || !stage.value) return
  if (!dragging.value) {
    if (Math.hypot(event.clientX - drag.start.x, event.clientY - drag.start.y) <= 5) return
    dragging.value = true
    keyboardFocus.value = false
    detailInteraction.close()
    drag.grab = {
      x: drag.grab.x / drag.originalSize.width * metrics.value.pill.width,
      y: drag.grab.y / drag.originalSize.height * metrics.value.pill.height,
    }
    store.dockEdge = 'none'
  }
  const rect = stage.value.getBoundingClientRect()
  position.value = clampPoint({
    x: event.clientX - rect.left - drag.grab.x,
    y: event.clientY - rect.top - drag.grab.y,
  }, bounds.value, metrics.value.pill)
}

function releaseDrag() {
  const completed = drag
  drag = null
  dragging.value = false
  pointerActive.value = false
  if (completed?.target.hasPointerCapture(completed.pointerId)) completed.target.releasePointerCapture(completed.pointerId)
}

function endDrag(event: PointerEvent) {
  if (!drag || event.pointerId !== drag.pointerId) return
  if (dragging.value) {
    const edge = nearestEdge(position.value, bounds.value, 20, metrics.value.pill)
    store.dockEdge = edge
    const size = compactSize.value
    position.value = dockPoint(edge, {
      x: position.value.x + (metrics.value.pill.width - size.width) / 2,
      y: position.value.y + (metrics.value.pill.height - size.height) / 2,
    }, bounds.value, size)
  } else if (drag.source === 'pill') {
    detailInteraction.activate('pointer', event.pointerType)
  }
  releaseDrag()
}

function cancelDrag(event: PointerEvent) {
  if (!drag || event.pointerId !== drag.pointerId) return
  store.dockEdge = drag.originalEdge
  position.value = drag.original
  store.detailOpen = drag.wasOpen
  releaseDrag()
}

function outsideClick(event: PointerEvent) {
  const target = event.target as Element
  if (!target.closest('.detail-positioner, .pill-positioner') && store.settings.autoCollapse && !store.pinned) detailInteraction.close()
}

async function activateWithKeyboard() {
  keyboardInput = true
  detailInteraction.activate('keyboard')
  if (store.detailOpen && isDocked.value) {
    await nextTick()
    pillHost.value?.querySelector<HTMLElement>('.docked-quota-panel')?.focus()
  }
}

function focusEntered() {
  if (keyboardInput && (dockedExpanded.value || floatingPanelVisible.value)) keyboardFocus.value = true
}
function focusLeft(event: FocusEvent) {
  const next = event.relatedTarget as Node | null
  if (!next || (!pillHost.value?.contains(next) && !panel.value?.contains(next))) keyboardFocus.value = false
}
function onPointerInput() { keyboardInput = false; keyboardFocus.value = false; restoreFocusAfterCollapse = false }
function releaseNavigationHold(event: PointerEvent) {
  const point = store.navigationHoldPoint
  if (point && Math.hypot(event.screenX - point.x, event.screenY - point.y) > 4) store.navigationHoldPoint = null
}

function onKeydown(event: KeyboardEvent) {
  if (mail.dialogOpen || store.displayEditorOpen) return
  if (event.key === 'Tab') keyboardInput = true
  if (event.key !== 'Escape') return
  if (drag) cancelDrag({ pointerId: drag.pointerId } as PointerEvent)
  else if (store.settingsOpen) store.closeSettings()
  else {
    keyboardFocus.value = false
    restoreFocusAfterCollapse = Boolean(pillHost.value?.contains(document.activeElement))
    detailInteraction.close()
    nextTick(() => { if (!dockMotion.isAnimating.value) restoreCapsuleFocus() })
  }
}

onMounted(() => {
  syncMetrics()
  if (stage.value) {
    stageObserver = new ResizeObserver(([entry]) => {
      if (!entry) return
      syncMetrics()
      bounds.value = { width: entry.contentRect.width, height: entry.contentRect.height }
      if (!initialized) { initialized = true; defaultPosition() }
      else position.value = dockPoint(store.dockEdge, position.value, bounds.value, compactSize.value)
    })
    stageObserver.observe(stage.value)
  }
  if (pillHost.value) {
    hostObserver = new ResizeObserver(syncMetrics)
    hostObserver.observe(pillHost.value)
  }
  if (panel.value) {
    panelObserver = new ResizeObserver(([entry]) => {
      if (entry && entry.contentRect.height > 0) panelSize.value = { width: entry.contentRect.width, height: entry.contentRect.height }
    })
    panelObserver.observe(panel.value)
  }
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('pointerdown', onPointerInput, true)
  window.addEventListener('pointermove', releaseNavigationHold)
})
onBeforeUnmount(() => {
  stageObserver?.disconnect(); panelObserver?.disconnect(); hostObserver?.disconnect()
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('pointerdown', onPointerInput, true)
  window.removeEventListener('pointermove', releaseNavigationHold)
})
</script>

<template>
  <div class="desktop-scene" :class="{ 'focus-scene': store.focusMode }" :data-theme="store.settings.theme" :style="{ '--panel-opacity': store.settings.opacity / 100 }">
    <div class="desktop-wallpaper" aria-hidden="true" />
    <div class="scene-label"><span /><span>桌面预览</span><span class="scene-resolution">{{ Math.round(bounds.width) }} × {{ Math.round(bounds.height) }}</span></div>
    <div class="desktop-clock" aria-hidden="true"><span>16:32</span><p>星期三，11 月 4 日</p></div>
    <div class="desktop-quote" aria-hidden="true"><span>LESS DISTRACTION. MORE CREATION.</span><p>把注意力，留给创造。</p></div>
    <div ref="stage" class="desktop-workarea" @pointerdown="outsideClick" @pointermove="moveDrag" @pointerup="endDrag" @pointercancel="cancelDrag" @lostpointercapture="event => { if (drag) cancelDrag(event) }">
      <div ref="pillHost" class="pill-positioner" :class="{ dragging, 'is-expanded': dockedExpanded }" :style="{ left: displayPosition.x + 'px', top: displayPosition.y + 'px', '--dock-max-width': Math.max(1, bounds.width - 24) + 'px', '--dock-max-height': Math.max(1, bounds.height - 24) + 'px' }" @pointerenter="detailInteraction.enterPill" @pointerleave="detailInteraction.leavePill" @focusin="focusEntered" @focusout="focusLeft">
        <FloatingPill v-show="!dockedExpanded && !dockMotion.isAnimating.value" :dragging="dragging" @pointerdown="event => startDrag(event)" @activate="activateWithKeyboard" />
        <Transition :css="false" @enter="dockMotion.enter" @leave="dockMotion.leave" @after-leave="dockMotion.cancel" @enter-cancelled="dockMotion.cancel" @leave-cancelled="dockMotion.cancel">
          <DockedQuotaPanel v-if="dockedExpanded && store.dockEdge !== 'none'" :edge="store.dockEdge" @dragstart="event => startDrag(event, 'expanded')" @close="detailInteraction.close" />
        </Transition>
      </div>
      <Transition name="detail-reveal">
      <div ref="panel" v-show="floatingPanelVisible" class="detail-positioner" :class="{ 'is-settings-layer': store.settingsOpen }" :style="{ left: detailPosition.x + 'px', top: detailPosition.y + 'px', width: Math.min(metrics.detailWidth, bounds.width - 24) + 'px', '--detail-max-height': detailMaxHeight + 'px' }" @pointerenter="detailInteraction.enterPanel" @pointerleave="detailInteraction.leavePanel" @focusin="focusEntered" @focusout="focusLeft"><QuotaDetailPanel /></div>
      </Transition>
      <div v-if="dragging" class="drag-edge-guides" aria-hidden="true"><span /><span /><span /></div>
    </div>
    <div class="scene-bottom-info"><span><AppIcon name="mouse" :size="13" />拖动胶囊吸附到顶部或左右两侧</span><span class="edge-label"><i />{{ edgeLabel }}</span></div>
  </div>
</template>
