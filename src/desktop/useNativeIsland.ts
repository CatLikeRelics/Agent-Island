import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWindow, monitorFromPoint, primaryMonitor, type Monitor } from '@tauri-apps/api/window'
import { usePreviewStore } from '../stores/preview'
import { useMailStore } from '../stores/mail'
import { useDetailInteraction } from '../composables/useDetailInteraction'
import { useDockExpansion } from '../composables/useDockExpansion'
import { DEFAULT_METRICS, nearestEdge, readLayoutMetrics, withMailNotification } from '../utils/geometry'
import type { Point } from '../types/quota'
import { desktopState, errorText, invoke, mijiaPlug, type Bootstrap, type CodexReport } from './bridge'
import { nativeLayout, shouldPinCapsule, type DesktopScreen, type Rect } from './layout'
import { mailWindowSize } from '../utils/display'
import { createPollingTask } from '../utils/polling'

interface PointerState { x: number; y: number; down: boolean; windowX: number; windowY: number; scale: number; fullscreen?: boolean }
export function useNativeIsland(stage: Ref<HTMLElement | undefined>, host: Ref<HTMLElement | undefined>, detail: Ref<HTMLElement | undefined>) {
  const store = usePreviewStore(), mail = useMailStore()
  const modalOpen = computed(() => mail.dialogOpen || store.displayEditorOpen || desktopState.backupOpen)
  const modalSize = computed(() => store.displayEditorOpen ? { width: 1120, height: 870 } : mail.readerOpen ? mailWindowSize(store.settings.display?.mailWindow ?? 'standard') : { width: 900, height: 600 })
  const screen = ref<DesktopScreen>({ area: { x: 0, y: 0, width: 1920, height: 1040 }, scale: 1 })
  const center = ref<Point>({ x: 960, y: 74 })
  const baseMetrics = ref(DEFAULT_METRICS)
  const metrics = computed(() => withMailNotification(baseMetrics.value, mail.hasUnread))
  const detailHeight = ref(484), dragging = ref(false), pointerActive = ref(false), keyboardFocus = ref(false)
  const interaction = useDetailInteraction(store, pointerActive, computed(() => store.settingsOpen || modalOpen.value || keyboardFocus.value || store.navigationHoldPoint !== null))
  const expanded = computed(() => store.dockEdge !== 'none' && store.detailOpen && !dragging.value)
  const floatingVisible = computed(() => !dragging.value && (store.settingsOpen || (store.dockEdge === 'none' && store.detailOpen)))
  const mailWindowFrame = ref<Rect>()
  const layout = computed(() => {
    const result = nativeLayout(screen.value, center.value, store.dockEdge, metrics.value, detailHeight.value, store.settingsOpen, modalOpen.value, dragging.value, modalSize.value)
    if (modalOpen.value && mailWindowFrame.value) result.frame = mailWindowFrame.value
    return result
  })
  const position = computed(() => expanded.value ? layout.value.expanded : layout.value.pill)
  const motion = useDockExpansion({ host, stage, expanded, edge: computed(() => store.dockEdge), disabled: dragging, compactRect: computed(() => layout.value.pill), expandedRect: computed(() => layout.value.expanded) })
  const floatingClosing = ref(false)
  const capsuleOnTop = computed(() => shouldPinCapsule({
    enabled: store.settings.alwaysOnTop,
    detailOpen: store.detailOpen,
    modalOpen: modalOpen.value,
    transitioning: motion.isAnimating.value || floatingClosing.value,
  }))
  const nativeWindow = getCurrentWindow()
  let appliedTopmost = false
  const cleanup: UnlistenFn[] = []
  let pointerTimer: ReturnType<typeof setTimeout> | undefined, saveTimer: ReturnType<typeof setTimeout> | undefined
  const quotaPolling = createPollingTask(() => store.refresh())
  const mailPolling = createPollingTask(() => mail.refresh())
  let pushRefreshTimer: ReturnType<typeof setTimeout> | undefined
  function queueMailRefresh() {
    if (desktopState.backupApplying) return
    clearTimeout(pushRefreshTimer)
    pushRefreshTimer = setTimeout(() => { if (mail.refreshing) queueMailRefresh(); else void mail.refresh() }, 250)
  }
  let observer: ResizeObserver | undefined, stopped = false, applying = false, needsLayout = false, ignored = false, priorDown = false
  let lastMonitorCheck = 0, hoveringPill = false, hoveringDetail = false
  let restoreFocus = false
  let autoHidden = false
  let navigationOrigin: Point | undefined
  let navigationVersion = 0
  let pending: { start: Point; grab: Point; source: 'pill' | 'expanded'; pointerType: string } | undefined
  const useMonitor = (monitor: Monitor | null) => {
    if (monitor) screen.value = { area: { ...monitor.workArea.position, ...monitor.workArea.size }, scale: monitor.scaleFactor }
  }
  async function applyLayout() {
    if (!desktopState.ready || stopped || (dragging.value && !needsLayout)) return
    if (applying) { needsLayout = true; return }
    applying = true
    try {
      do {
        needsLayout = false
        const frame = layout.value.frame
        const pin = capsuleOnTop.value
        // Lower the window before revealing a larger surface and only raise it once compact.
        if (!pin && appliedTopmost) {
          await nativeWindow.setAlwaysOnTop(false)
          appliedTopmost = false
        }
        await invoke('native_bounds', { ...frame })
        if (pin && capsuleOnTop.value && !appliedTopmost) {
          await nativeWindow.setAlwaysOnTop(true)
          appliedTopmost = true
        }
      } while (needsLayout && !stopped)
    } catch (error) { desktopState.startupError = errorText(error) }
    finally { applying = false }
  }
  watch([() => JSON.stringify(layout.value.frame), capsuleOnTop], () => { if (!dragging.value && !(modalOpen.value && mailWindowFrame.value)) void applyLayout() }, { flush: 'post' })
  watch(() => [modalOpen.value, store.displayEditorOpen, mail.readerOpen, mail.accountsOpen, modalSize.value.width, modalSize.value.height], async () => {
    const open = modalOpen.value
    mailWindowFrame.value = undefined
    const minWidth = Math.max(100, Math.min(560, screen.value.area.width / screen.value.scale - 24))
    const minHeight = Math.max(100, Math.min(360, screen.value.area.height / screen.value.scale - 24))
    await invoke('native_mail_mode', { enabled: open, minWidth, minHeight }).catch(() => {})
    await applyLayout()
  })
  function restoreCapsuleFocus() {
    if (!restoreFocus || store.detailOpen) return
    restoreFocus = false
    nextTick(() => host.value?.querySelector<HTMLElement>('.floating-pill')?.focus())
  }
  watch(motion.isAnimating, animating => { if (!animating) restoreCapsuleFocus() }, { flush: 'post' })
  watch(() => store.navigationHoldPoint, async point => {
    const version = ++navigationVersion; navigationOrigin = undefined
    if (!point) return
    const pointer = await invoke<PointerState>('native_pointer').catch(() => null)
    if (pointer && version === navigationVersion && store.navigationHoldPoint) navigationOrigin = { x: pointer.x, y: pointer.y }
  }, { flush: 'sync' })
  watch(() => store.settings, () => {
    if (!desktopState.ready || desktopState.backupApplying) return
    clearTimeout(saveTimer)
    saveTimer = setTimeout(() => { void store.saveSettings().catch(() => {}) }, 400)
  }, { deep: true })
  watch(() => store.settings.refreshSeconds, seconds => { if (desktopState.ready && !desktopState.backupApplying) quotaPolling.start(seconds) })
  watch(() => store.settings.mailRefreshSeconds, seconds => { if (desktopState.ready && !desktopState.backupApplying) mailPolling.start(seconds) })
  watch(() => desktopState.backupApplying, busy => {
    if (busy) {
      clearTimeout(saveTimer)
      clearTimeout(pushRefreshTimer)
      quotaPolling.stop()
      mailPolling.stop()
    } else if (desktopState.ready) {
      quotaPolling.start(store.settings.refreshSeconds)
      mailPolling.start(store.settings.mailRefreshSeconds)
    }
  }, { flush: 'sync' })
  async function savePosition() { await invoke('dock_save', { dock: { edge: store.dockEdge, anchor: layout.value.center } }).catch(error => { desktopState.startupError = errorText(error) }) }
  function hit(element: HTMLElement | undefined, x: number, y: number) {
    if (!element || !element.getClientRects().length || getComputedStyle(element).display === 'none') return false
    const rect = element.getBoundingClientRect()
    return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom
  }
  async function pollPointer() {
    if (stopped) return
    try {
      const pointer = await invoke<PointerState>('native_pointer')
      const shouldHide = Boolean(store.settings.hideInFullscreen && pointer.fullscreen)
      if (shouldHide !== autoHidden) {
        await invoke('native_auto_hide', { hide: shouldHide }); autoHidden = shouldHide
        if (shouldHide) { pending = undefined; pointerActive.value = false; store.navigationHoldPoint = null }
      }
      if (store.navigationHoldPoint && navigationOrigin && Math.hypot(pointer.x - navigationOrigin.x, pointer.y - navigationOrigin.y) > 4 * pointer.scale) store.navigationHoldPoint = null
      if (dragging.value) {
        if (!pointer.down) {
          useMonitor(await monitorFromPoint(pointer.x, pointer.y))
          const { area, scale } = screen.value
          const size = metrics.value.pill
          const freePoint = { x: (pointer.windowX - area.x) / scale, y: (pointer.windowY - area.y) / scale }
          store.dockEdge = nearestEdge(freePoint, { width: area.width / scale, height: area.height / scale }, 20, size)
          center.value = { x: pointer.windowX + size.width * scale / 2, y: pointer.windowY + size.height * scale / 2 }
          dragging.value = false; pointerActive.value = false; pending = undefined
          await nextTick(); await applyLayout(); await savePosition()
        }
      } else if (desktopState.ready) {
        if (Date.now() - lastMonitorCheck > 2000 && !modalOpen.value) {
          lastMonitorCheck = Date.now()
          const previous = JSON.stringify(screen.value)
          useMonitor(await monitorFromPoint(center.value.x, center.value.y) ?? await primaryMonitor())
          if (JSON.stringify(screen.value) !== previous) { center.value = layout.value.center; await savePosition() }
        }
        const x = (pointer.x - pointer.windowX) / pointer.scale, y = (pointer.y - pointer.windowY) / pointer.scale
        const onPill = !modalOpen.value && hit(host.value, x, y)
        const onDetail = !modalOpen.value && floatingVisible.value && hit(detail.value, x, y)
        if (!autoHidden && onPill !== hoveringPill) { hoveringPill = onPill; onPill ? interaction.enterPill() : interaction.leavePill() }
        if (!autoHidden && onDetail !== hoveringDetail) { hoveringDetail = onDetail; onDetail ? interaction.enterPanel() : interaction.leavePanel() }
        const ignore = !modalOpen.value && !onPill && !onDetail && !pointerActive.value
        if (ignore !== ignored) { await invoke('native_cursor_events', { ignore }); ignored = ignore }
        if (pointer.down && !priorDown && ignore && !store.pinned && store.settings.autoCollapse && !store.settingsOpen) interaction.close()
      }
      priorDown = pointer.down
    } catch { /* A hidden or closing webview can temporarily reject cursor reads. */ }
    if (!stopped) pointerTimer = setTimeout(pollPointer, 50)
  }
  function startPointer(event: PointerEvent, source: 'pill' | 'expanded' = 'pill') {
    if (event.button !== 0 || (event.target as Element).closest('[data-mail-trigger], input, select, a') || (source === 'expanded' && (event.target as Element).closest('button'))) return
    motion.finish()
    const rect = host.value?.getBoundingClientRect()
    if (!rect) return
    pointerActive.value = true
    pending = { start: { x: event.screenX, y: event.screenY }, grab: { x: (event.clientX - rect.x) / rect.width, y: (event.clientY - rect.y) / rect.height }, source, pointerType: event.pointerType }
  }
  async function pointerMove(event: PointerEvent) {
    if (!pending || dragging.value || Math.hypot(event.screenX - pending.start.x, event.screenY - pending.start.y) <= 5) return
    const grab = pending.grab
    dragging.value = true; keyboardFocus.value = false; interaction.close(); store.dockEdge = 'none'
    const pointer = await invoke<PointerState>('native_pointer')
    useMonitor(await monitorFromPoint(pointer.x, pointer.y))
    const size = metrics.value.pill, scale = screen.value.scale
    center.value = { x: pointer.x + (0.5 - grab.x) * size.width * scale, y: pointer.y + (0.5 - grab.y) * size.height * scale }
    await nextTick()
    needsLayout = true; await applyLayout(); needsLayout = false
    if (!pointer.down) { dragging.value = false; pointerActive.value = false; pending = undefined; void applyLayout(); return }
    await invoke('native_cursor_events', { ignore: false }); ignored = false
    await nativeWindow.startDragging().catch(error => { dragging.value = false; pointerActive.value = false; pending = undefined; desktopState.startupError = errorText(error) })
  }
  function pointerUp() {
    if (!pending || dragging.value) return
    if (pending.source === 'pill') interaction.activate('pointer', pending.pointerType)
    pending = undefined; pointerActive.value = false
  }
  async function activateKeyboard() {
    keyboardFocus.value = true; interaction.activate('keyboard')
    await nextTick(); host.value?.querySelector<HTMLElement>('.docked-quota-panel')?.focus()
  }
  function keydown(event: KeyboardEvent) {
    if (modalOpen.value) return
    if (event.key === 'Escape') {
      keyboardFocus.value = false
      if (store.settingsOpen) store.closeSettings()
      else {
        restoreFocus = Boolean(host.value?.contains(document.activeElement)); interaction.close()
        nextTick(() => { if (!motion.isAnimating.value) restoreCapsuleFocus() })
      }
    }
  }
  function documentPointerDown(event: PointerEvent) {
    keyboardFocus.value = false; restoreFocus = false
    const target = event.target as Element
    if (event.button === 0 && modalOpen.value && target.closest('.mail-dialog-header') && !target.closest('button')) void nativeWindow.startDragging()
  }
  async function resetPosition() {
    useMonitor(await primaryMonitor()); store.dockEdge = 'none'; store.detailOpen = false
    const { area, scale } = screen.value
    center.value = { x: area.x + area.width / 2, y: area.y + 74 * scale }
    await applyLayout(); await savePosition()
  }
  onMounted(async () => {
    baseMetrics.value = readLayoutMetrics(getComputedStyle(stage.value!))
    try {
      const boot = await invoke<Bootstrap>('desktop_bootstrap')
      Object.assign(mijiaPlug, boot.mijiaPlug)
      store.hydrateDesktop(boot.config); mail.accounts = boot.config.accounts
      desktopState.settingsError = boot.autostartError ?? ''
      Object.assign(desktopState, { deepseekConfigured: boot.deepseekConfigured, codexDetected: boot.codexDetected ?? '', codexExecutable: boot.config.codexExecutable, codexHome: boot.config.codexHome, codexReport: boot.codexReport ?? null })
      const saved = boot.config.dock.anchor
      useMonitor(saved ? await monitorFromPoint(saved.x, saved.y) : await primaryMonitor())
      center.value = saved ?? { x: screen.value.area.x + screen.value.area.width / 2, y: screen.value.area.y + 74 * screen.value.scale }
      await nextTick(); desktopState.ready = true
      cleanup.push(await listen<string>('mail-changed', queueMailRefresh))
      cleanup.push(await listen<Record<string, string>>('mail-watch-status', event => { mail.deliveryModes = event.payload }))
      cleanup.push(await listen<CodexReport>('codex-detected', event => {
        desktopState.codexReport = event.payload
        desktopState.codexDetected = event.payload.path ?? ''
      }))
      await applyLayout(); await invoke('native_show')
      void store.refresh(); void mail.refresh()
      quotaPolling.start(store.settings.refreshSeconds); mailPolling.start(store.settings.mailRefreshSeconds)
      observer = new ResizeObserver(entries => { const height = entries[0]?.contentRect.height; if (height && height > 80 && Math.abs(height - detailHeight.value) > 1) detailHeight.value = height })
      if (detail.value) observer.observe(detail.value)
      cleanup.push(await listen<string>('native-action', event => {
        ignored = false
        if (event.payload === 'settings') store.openSettings()
        else if (event.payload === 'refresh') { void store.refresh(); void mail.refresh() }
        else if (event.payload === 'reset') void resetPosition()
        else if (event.payload === 'show') { store.detailOpen = false; void applyLayout() }
      }))
      cleanup.push(await nativeWindow.onScaleChanged(async () => {
        if (modalOpen.value) { await captureMailFrame(); return }
        useMonitor(await monitorFromPoint(center.value.x, center.value.y)); if (!dragging.value) void applyLayout()
      }))
      async function captureMailFrame() {
        if (!modalOpen.value || applying) return
        const [pointer, size] = await Promise.all([invoke<PointerState>('native_pointer').catch(() => null), nativeWindow.innerSize().catch(() => null)])
        if (!modalOpen.value || applying || !pointer || !size) return
        mailWindowFrame.value = { x: pointer.windowX, y: pointer.windowY, width: size.width / pointer.scale, height: size.height / pointer.scale }
      }
      cleanup.push(await nativeWindow.onResized(captureMailFrame))
      cleanup.push(await nativeWindow.onMoved(event => {
        if (modalOpen.value && !applying) mailWindowFrame.value = { ...layout.value.frame, x: event.payload.x, y: event.payload.y }
      }))
    } catch (error) { desktopState.startupError = errorText(error); desktopState.ready = true; await invoke('native_show').catch(() => {}) }
    void pollPointer()
    window.addEventListener('pointermove', pointerMove); window.addEventListener('pointerup', pointerUp); window.addEventListener('keydown', keydown); document.addEventListener('pointerdown', documentPointerDown)
  })
  onBeforeUnmount(() => {
    stopped = true; clearTimeout(pointerTimer); clearTimeout(saveTimer); clearTimeout(pushRefreshTimer); quotaPolling.stop(); mailPolling.stop(); observer?.disconnect(); cleanup.forEach(unlisten => unlisten())
    window.removeEventListener('pointermove', pointerMove); window.removeEventListener('pointerup', pointerUp); window.removeEventListener('keydown', keydown); document.removeEventListener('pointerdown', documentPointerDown)
  })
  return { store, mail, modalOpen, layout, position, expanded, floatingVisible, floatingClosing, dragging, motion, interaction, startPointer, activateKeyboard, screen }
}
