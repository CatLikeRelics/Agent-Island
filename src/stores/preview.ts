import { computed, ref, watch } from 'vue'
import { acceptHMRUpdate, defineStore } from 'pinia'
import { createMockProvider, createMockSnapshots } from '../providers/mock'
import type { DockEdge, IslandPage, IslandPageId, PageScope, Point, PreviewScenario, PreviewSettings, QuotaPage, QuotaShape, Theme } from '../types/quota'
import { adjacentPageId } from '../utils/pagination'
import { useMailStore } from './mail'
import { desktopState, emptyQuota, errorText, invoke, isDesktop, mijiaPlug } from '../desktop/bridge'
import type { DesktopConfig } from '../desktop/bridge'
import type { QuotaSnapshot } from '../types/quota'
import { defaultDisplaySettings, normalizeDisplaySettings, type DisplaySettings } from '../utils/display'

function defaultSettings(): PreviewSettings {
  return { theme: 'glass', detailTrigger: 'hover', refreshSeconds: 60, mailRefreshSeconds: 60, alwaysOnTop: true, autoCollapse: true, autostart: false, hideInFullscreen: true, memoEnabled: false, opacity: 94, display: defaultDisplaySettings() }
}

export const usePreviewStore = defineStore('preview', () => {
  const mail = useMailStore()
  const scenario = ref<PreviewScenario>('normal')
  const shape = ref<QuotaShape>('dual')
  const longBalance = ref(false)
  const dockEdge = ref<DockEdge>('none')
  const detailOpen = ref(!isDesktop)
  const pinned = ref(false)
  const activeTab = ref<'quota' | 'mail' | 'power' | 'memo' | 'settings'>('quota')
  const settingsOpen = ref(false)
  const displayEditorOpen = ref(false)
  const displayEditorScope = ref<'detail' | 'dock' | 'usage'>('detail')
  function openDisplayEditor(scope: 'detail' | 'dock' | 'usage' = 'detail') { displayEditorScope.value = scope; displayEditorOpen.value = true }
  const navigationHoldPoint = ref<Point | null>(null)
  const pageScope = ref<PageScope>('all')
  const activePageId = ref<IslandPageId>('codex')
  const focusMode = ref(false)
  const layoutVersion = ref(0)
  const refreshing = ref(false)
  const lastRefreshed = ref(false)
  const settings = ref<PreviewSettings>(defaultSettings())
  const realSnapshots = ref<QuotaSnapshot[]>([emptyQuota('codex'), emptyQuota('deepseek')])
  const snapshots = computed(() => isDesktop ? realSnapshots.value.map(snapshot => refreshing.value ? { ...snapshot, status: 'refreshing' as const } : snapshot) : createMockSnapshots(refreshing.value ? 'refreshing' : scenario.value, shape.value, longBalance.value))
  const codex = computed(() => snapshots.value[0]!)
  const deepseek = computed(() => snapshots.value[1]!)
  const quotaPages = computed<QuotaPage[]>(() => snapshots.value
    .filter((snapshot) => pageScope.value === 'all' || snapshot.providerId === pageScope.value)
    .map((snapshot) => ({ id: snapshot.providerId, title: snapshot.providerId === 'codex' ? snapshot.accountLabel ?? (isDesktop ? 'Codex' : 'Codex · Plus') : 'DeepSeek', snapshot })))
  const pages = computed<IslandPage[]>(() => [
    ...quotaPages.value.map(page => ({ ...page, kind: 'quota' as const })),
    ...(pageScope.value === 'all' || pageScope.value === 'mail' ? [{ id: 'mail' as const, title: '邮箱', kind: 'mail' as const }] : []),
    ...(isDesktop && mijiaPlug.enabled && pageScope.value === 'all' ? [{ id: 'power' as const, title: mijiaPlug.name, kind: 'power' as const }] : []),
    ...(settings.value.memoEnabled && (pageScope.value === 'all' || pageScope.value === 'memo') ? [{ id: 'memo' as const, title: '备忘录', kind: 'memo' as const }] : []),
  ])
  const activePage = computed(() => pages.value.find((page) => page.id === activePageId.value) ?? pages.value[0])
  watch(() => pages.value.map((page) => page.id).join(','), () => {
    if (!pages.value.some((page) => page.id === activePageId.value) && pages.value[0]) activePageId.value = pages.value[0].id
  }, { flush: 'sync' })
  watch(detailOpen, (open) => {
    if (!open) { settingsOpen.value = false; activeTab.value = 'quota'; navigationHoldPoint.value = null }
  }, { flush: 'sync' })
  watch(() => mijiaPlug.enabled, (enabled) => {
    if (!enabled && activeTab.value === 'power') activeTab.value = 'quota'
  })
  watch(() => settings.value.memoEnabled, enabled => {
    if (!enabled && activeTab.value === 'memo') activeTab.value = 'quota'
    if (!enabled && pageScope.value === 'memo') pageScope.value = 'all'
  }, { flush: 'sync' })
  const isRefreshing = computed(() => refreshing.value || scenario.value === 'refreshing')
  const updateLabel = computed(() => scenario.value === 'stale' ? '12 分钟前更新' : isRefreshing.value ? '正在更新…' : lastRefreshed.value ? '刚刚更新' : '更新于刚刚')

  function setTheme(theme: Theme) { settings.value.theme = theme }
  function setScenario(value: PreviewScenario) { scenario.value = value; lastRefreshed.value = false }
  function selectPage(id: IslandPageId) {
    if (pages.value.some((page) => page.id === id)) activePageId.value = id
  }
  function stepPage(direction: -1 | 1) {
    const nextId = adjacentPageId(pages.value.map((page) => page.id), activePageId.value, direction)
    if (nextId) activePageId.value = nextId
  }
  function openMailbox(event?: MouseEvent) {
    if (event && event.detail > 0 && settings.value.detailTrigger === 'hover') navigationHoldPoint.value = { x: event.screenX, y: event.screenY }
    if (!pages.value.some(page => page.id === 'mail')) pageScope.value = 'all'
    activePageId.value = 'mail'; activeTab.value = 'mail'; settingsOpen.value = false; detailOpen.value = true
  }
  function openSettings() { settingsOpen.value = true; activeTab.value = 'settings'; detailOpen.value = true }
  function closeSettings() { settingsOpen.value = false; activeTab.value = 'quota' }
  async function refresh() {
    if (refreshing.value || desktopState.backupApplying) return
    refreshing.value = true
    try {
      if (isDesktop) {
        realSnapshots.value = await invoke<QuotaSnapshot[]>('quota_refresh')
        lastRefreshed.value = true
        return
      }
      await createMockProvider('codex', () => codex.value).fetchQuota()
      scenario.value = 'normal'
      lastRefreshed.value = true
    } catch (error) {
      realSnapshots.value = realSnapshots.value.map(snapshot => ({ ...snapshot, status: 'error', error: errorText(error) }))
    } finally { refreshing.value = false }
  }
  function hydrateDesktop(config: DesktopConfig) {
    settings.value = { ...defaultSettings(), ...config.settings, display: normalizeDisplaySettings(config.settings.display) }
    dockEdge.value = config.dock.edge
    realSnapshots.value = ['codex', 'deepseek'].map(id => {
      const cached = config.quotaCache.find(snapshot => snapshot.providerId === id)
      return cached ? { ...cached, status: 'stale' as const } : emptyQuota(id as 'codex' | 'deepseek')
    })
  }
  async function saveSettings() {
    if (!isDesktop || !desktopState.ready || desktopState.backupApplying) return
    try { await invoke('settings_save', { settings: JSON.parse(JSON.stringify(settings.value)) }); desktopState.settingsError = '' }
    catch (error) { desktopState.settingsError = errorText(error); throw error }
  }
  async function saveDisplaySettings(display: DisplaySettings) {
    const next = { ...settings.value, display: normalizeDisplaySettings(display) }
    if (isDesktop) await invoke('settings_save', { settings: JSON.parse(JSON.stringify(next)) })
    settings.value = next; desktopState.settingsError = ''; displayEditorOpen.value = false
  }
  function applyMigratedSettings(incoming: PreviewSettings, deepseekChanged: boolean) {
    settings.value = { ...incoming, display: normalizeDisplaySettings(incoming.display) }
    if (deepseekChanged) setSnapshot(emptyQuota('deepseek'))
  }
  function setSnapshot(snapshot: QuotaSnapshot) {
    realSnapshots.value = realSnapshots.value.map(item => item.providerId === snapshot.providerId ? snapshot : item)
  }
  function reset() {
    scenario.value = 'normal'; shape.value = 'dual'; longBalance.value = false; displayEditorOpen.value = false
    dockEdge.value = 'none'; detailOpen.value = true; pinned.value = false
    activeTab.value = 'quota'; settingsOpen.value = false; navigationHoldPoint.value = null; pageScope.value = 'all'; activePageId.value = 'codex'; layoutVersion.value++
    settings.value = defaultSettings()
    mail.reset()
  }
  return { scenario, shape, longBalance, dockEdge, detailOpen, pinned, activeTab, settingsOpen, displayEditorOpen, displayEditorScope, openDisplayEditor, navigationHoldPoint, pageScope, activePageId, quotaPages, pages, activePage, focusMode, layoutVersion, settings, codex, deepseek, isRefreshing, updateLabel, setTheme, setScenario, selectPage, stepPage, openMailbox, openSettings, closeSettings, refresh, reset, hydrateDesktop, applyMigratedSettings, setSnapshot, saveSettings, saveDisplaySettings }
})

if (import.meta.hot) import.meta.hot.accept(acceptHMRUpdate(usePreviewStore, import.meta.hot))
