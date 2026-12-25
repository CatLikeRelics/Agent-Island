import { onScopeDispose, ref, watch, type Ref } from 'vue'
import type { PreviewSettings } from '../types/quota'

export const HOVER_OPEN_DELAY = 180
export const HOVER_CLOSE_DELAY = 300

interface DetailState {
  detailOpen: boolean
  pinned: boolean
  settings: PreviewSettings
}

export function useDetailInteraction(state: DetailState, pointerActive: Ref<boolean>, protectedInteraction: Ref<boolean> = ref(false)) {
  const overPill = ref(false)
  const overPanel = ref(false)
  let openTimer: ReturnType<typeof setTimeout> | undefined
  let closeTimer: ReturnType<typeof setTimeout> | undefined

  function clearTimers() {
    clearTimeout(openTimer)
    clearTimeout(closeTimer)
  }

  function scheduleClose() {
    clearTimers()
    if (state.settings.detailTrigger !== 'hover' || !state.settings.autoCollapse || state.pinned || pointerActive.value || protectedInteraction.value || overPill.value || overPanel.value) return
    closeTimer = setTimeout(() => {
      if (!overPill.value && !overPanel.value && !state.pinned && !pointerActive.value && !protectedInteraction.value) state.detailOpen = false
    }, HOVER_CLOSE_DELAY)
  }

  function enterPill(event?: PointerEvent) {
    if (event?.pointerType === 'touch') return
    overPill.value = true
    clearTimers()
    if (state.settings.detailTrigger !== 'hover' || pointerActive.value) return
    openTimer = setTimeout(() => {
      if (overPill.value && !pointerActive.value) state.detailOpen = true
    }, HOVER_OPEN_DELAY)
  }

  function leavePill() {
    overPill.value = false
    scheduleClose()
  }

  function enterPanel() {
    overPanel.value = true
    clearTimers()
  }

  function leavePanel() {
    overPanel.value = false
    scheduleClose()
  }

  function activate(input: 'pointer' | 'keyboard', pointerType = 'mouse') {
    clearTimers()
    // A click in hover mode keeps the already opened panel available.
    // Keyboard and touch users can toggle in either mode.
    if (state.settings.detailTrigger === 'hover' && input === 'pointer' && pointerType !== 'touch') state.detailOpen = true
    else state.detailOpen = !state.detailOpen
  }

  function close() {
    clearTimers()
    state.detailOpen = false
  }

  watch(() => state.settings.detailTrigger, clearTimers, { flush: 'sync' })
  watch(pointerActive, (active) => { if (active) clearTimers() }, { flush: 'sync' })
  watch(protectedInteraction, (protectedNow) => { if (protectedNow) clearTimers(); else scheduleClose() }, { flush: 'sync' })
  watch(() => state.detailOpen, (open) => { if (!open) clearTimers() }, { flush: 'sync' })
  watch(() => [state.pinned, state.settings.autoCollapse], () => {
    if (!state.pinned && state.settings.autoCollapse) scheduleClose()
    else clearTimers()
  }, { flush: 'sync' })
  onScopeDispose(clearTimers)

  return { enterPill, leavePill, enterPanel, leavePanel, activate, close }
}
