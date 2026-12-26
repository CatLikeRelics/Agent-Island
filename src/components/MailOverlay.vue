<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { usePreviewStore } from '../stores/preview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { desktopState, errorText, isDesktop } from '../desktop/bridge'
import { resizeMailRect, type MailRect, type MailResizeDirection } from '../utils/mailResize'
import { mailWindowSize, normalizeDisplaySettings } from '../utils/display'

const props = defineProps<{ open: boolean; label: string; variant?: string }>()
const emit = defineEmits<{ close: [] }>()
const preview = usePreviewStore()
const dialog = ref<HTMLDialogElement>()
const maximized = ref(false)
async function updateMaximized() {
  if (!props.open) { maximized.value = false; return }
  if (isDesktop) {
    const native = getCurrentWindow()
    const states = await Promise.all([native.isMaximized().catch(() => false), native.isFullscreen().catch(() => false)])
    maximized.value = props.open && (states.some(Boolean) || (window.innerWidth >= window.screen.availWidth - 2 && window.innerHeight >= window.screen.availHeight - 2))
  } else {
    const rect = dialog.value?.getBoundingClientRect()
    maximized.value = Boolean(rect && rect.width >= window.innerWidth - 1 && rect.height >= window.innerHeight - 1)
  }
}
const resized = ref<MailRect>()
const preferredSize = computed(() => props.variant === 'display-settings-dialog' ? { width: 1120, height: 870 } : props.variant === 'memo-preview-dialog' ? { width: 1120, height: 740 } : props.variant === 'mail-reader' ? mailWindowSize(normalizeDisplaySettings(preview.settings.display).mailWindow) : { width: 900, height: 600 })
watch(preferredSize, () => { resized.value = undefined })
const directions: MailResizeDirection[] = ['North', 'NorthEast', 'East', 'SouthEast', 'South', 'SouthWest', 'West', 'NorthWest']
let resizing: { direction: MailResizeDirection; x: number; y: number; rect: MailRect } | undefined
const resizeStyle = computed(() => !isDesktop && resized.value ? { left: resized.value.x + 'px', top: resized.value.y + 'px', width: resized.value.width + 'px', height: resized.value.height + 'px', margin: '0' } : {})
async function startResize(event: PointerEvent, direction: MailResizeDirection) {
  if (event.button !== 0) return
  if (isDesktop) {
    try { await getCurrentWindow().startResizeDragging(direction) } catch (error) { desktopState.startupError = errorText(error) }
    return
  }
  const rect = dialog.value!.getBoundingClientRect()
  resizing = { direction, x: event.clientX, y: event.clientY, rect: { x: rect.x, y: rect.y, width: rect.width, height: rect.height } }
  ;(event.target as HTMLElement).setPointerCapture(event.pointerId)
}
function resize(event: PointerEvent) {
  if (!resizing) return
  resized.value = resizeMailRect(resizing.rect, resizing.direction, { x: event.clientX - resizing.x, y: event.clientY - resizing.y }, { width: window.innerWidth, height: window.innerHeight })
}
async function synchronize() {
  await nextTick()
  if (props.open && resized.value && !isDesktop) {
    const width = Math.min(resized.value.width, window.innerWidth - 24), height = Math.min(resized.value.height, window.innerHeight - 24)
    resized.value = { x: Math.max(12, Math.min(resized.value.x, window.innerWidth - width - 12)), y: Math.max(12, Math.min(resized.value.y, window.innerHeight - height - 12)), width, height }
  }
  if (props.open && !dialog.value?.open) dialog.value?.showModal()
  else if (!props.open && dialog.value?.open) dialog.value.close()
  void updateMaximized()
}
watch(() => props.open, synchronize)
onMounted(() => { void synchronize(); window.addEventListener('resize', updateMaximized) })
onBeforeUnmount(() => window.removeEventListener('resize', updateMaximized))
function backdropClick(event: MouseEvent) {
  if (event.target !== dialog.value) return
  const rect = dialog.value.getBoundingClientRect()
  if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) emit('close')
}
</script>

<template>
  <Teleport to="body">
    <dialog ref="dialog" class="mail-overlay product-surface" :class="[variant, { 'is-maximized': maximized }]" :aria-label="label" :data-theme="preview.settings.theme" :style="{ '--panel-opacity': preview.settings.opacity / 100, '--overlay-width': preferredSize.width + 'px', '--overlay-height': preferredSize.height + 'px', ...resizeStyle }" @cancel.prevent="emit('close')" @click="backdropClick" @keydown.stop><slot v-if="open" /><template v-if="open"><span v-for="direction in directions" :key="direction" class="mail-resize-handle" :class="`resize-${direction}`" :data-resize-direction="direction" aria-hidden="true" @pointerdown.stop.prevent="startResize($event, direction)" @pointermove.stop="resize" @pointerup="resizing = undefined" @pointercancel="resizing = undefined" /></template></dialog>
  </Teleport>
</template>
