import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, disposePinia, setActivePinia, type Pinia } from 'pinia'
import { adjacentPageId } from '../src/utils/pagination'
import { usePreviewStore } from '../src/stores/preview'

describe('page navigation', () => {
  it('handles empty, single and multi-page lists', () => {
    expect(adjacentPageId([], 'codex', 1)).toBeUndefined()
    expect(adjacentPageId(['codex'], 'codex', -1)).toBe('codex')
    expect(adjacentPageId(['codex', 'deepseek'], 'codex', -1)).toBe('deepseek')
    expect(adjacentPageId(['codex', 'deepseek'], 'deepseek', 1)).toBe('codex')
    expect(adjacentPageId(['codex', 'deepseek', 'another'], 'deepseek', 1)).toBe('another')
    expect(adjacentPageId(['codex', 'deepseek'], 'missing', 1)).toBe('codex')
  })
})

describe('quota page state', () => {
  let pinia: Pinia
  beforeEach(() => { pinia = createPinia(); setActivePinia(pinia) })
  afterEach(() => disposePinia(pinia))

  it('starts on Codex with two model pages and hover opening', () => {
    const store = usePreviewStore()
    expect(store.quotaPages.map(page => page.id)).toEqual(['codex', 'deepseek'])
    expect(store.activePage?.id).toBe('codex')
    expect(store.settings.detailTrigger).toBe('hover')
  })

  it('cycles in either direction and supports direct page selection', () => {
    const store = usePreviewStore()
    store.stepPage(-1)
    expect(store.activePage?.id).toBe('mail')
    store.stepPage(1)
    expect(store.activePage?.id).toBe('codex')
    store.selectPage('deepseek')
    expect(store.activePage?.kind === 'quota' && store.activePage.snapshot.balances[0]?.balance).toBe('128.50')
    expect(store.activePage?.kind === 'quota' && store.activePage.snapshot.periods).toEqual([])
  })

  it('preserves the page across collapse, dock changes, themes and refresh', async () => {
    vi.useFakeTimers()
    try {
      const store = usePreviewStore()
      store.selectPage('deepseek')
      store.detailOpen = false
      store.dockEdge = 'right'
      store.detailOpen = true
      store.dockEdge = 'top'
      store.setTheme('light')
      const refreshed = store.refresh()
      await vi.advanceTimersByTimeAsync(850)
      await refreshed
      expect(store.activePageId).toBe('deepseek')
    } finally { vi.useRealTimers() }
  })

  it('selects an available page when the model list is reduced', () => {
    const store = usePreviewStore()
    store.pageScope = 'deepseek'
    expect(store.quotaPages).toHaveLength(1)
    expect(store.activePageId).toBe('deepseek')
    store.stepPage(1)
    expect(store.activePageId).toBe('deepseek')
    store.selectPage('codex')
    expect(store.activePageId).toBe('deepseek')
    store.pageScope = 'all'
    expect(store.activePageId).toBe('deepseek')
    store.pageScope = 'codex'
    expect(store.activePageId).toBe('codex')
  })

  it('keeps the model while settings open and resets explicitly', () => {
    const store = usePreviewStore()
    store.selectPage('deepseek')
    store.openSettings()
    expect(store.settingsOpen).toBe(true)
    store.closeSettings()
    expect(store.activePageId).toBe('deepseek')
    expect(store.detailOpen).toBe(true)
    store.openSettings()
    store.detailOpen = false
    expect(store.settingsOpen).toBe(false)
    expect(store.activeTab).toBe('quota')
    store.reset()
    expect(store.activePageId).toBe('codex')
    expect(store.settings.detailTrigger).toBe('hover')
  })
})
