import { readFileSync } from 'node:fs'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, disposePinia, setActivePinia, type Pinia } from 'pinia'
import { defaultDisplaySettings, defaultDockFontSettings, defaultUsageFontSettings, displayStyles, mailContentScale, normalizeDisplaySettings, normalizeDockFontSettings, normalizeUsageFontSettings, usageFontStyles } from '../src/utils/display'
import { usePreviewStore } from '../src/stores/preview'
import type { DesktopConfig } from '../src/desktop/bridge'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('../src/desktop/bridge', () => ({ isDesktop: true, invoke, desktopState: {}, mijiaPlug: { enabled: false }, errorText: String, emptyQuota: (providerId: string) => ({ providerId, periods: [], balances: [] }) }))
let pinia: Pinia
beforeEach(() => { pinia = createPinia(); setActivePinia(pinia); invoke.mockReset() })
afterEach(() => disposePinia(pinia))
describe('display settings', () => {
  it('migrates an older config without changing its existing preferences', () => {
    const store = usePreviewStore()
    const config = { settings: { theme: 'light', opacity: 81 }, dock: { edge: 'left' }, quotaCache: [] } as unknown as DesktopConfig
    store.hydrateDesktop(config)
    expect(store.settings.theme).toBe('light'); expect(store.settings.opacity).toBe(81)
    expect(store.settings.display).toEqual(defaultDisplaySettings())
  })
  it('bounds invalid font settings and falls back from unknown mail presets', () => {
    expect(normalizeDisplaySettings({ scale: Infinity, titleSize: 100, bodySize: -1, metaSize: 10.8, mailWindow: 'other' as never })).toEqual({ ...defaultDisplaySettings(), scale: 100, titleSize: 24, bodySize: 10, metaSize: 11, mailWindow: 'standard' })
  })
  it('uses one scale for preview and actual typography while keeping capsule metrics untouched', () => {
    const settings = { ...defaultDisplaySettings(), scale: 115, mailWindow: 'spacious' as const }
    const styles = displayStyles(settings)
    expect(styles['--detail-font-heading']).toBe('18.4px')
    expect(styles['--detail-font-body']).toBe('14.95px')
    expect(styles['--mail-reader-width']).toBe('1100px')
    expect(Object.keys(styles).some(key => key.startsWith('--pill'))).toBe(false)
    expect(mailContentScale(settings)).toBe(115)
  })
  it('keeps docked fonts independent from floating details and email fonts', () => {
    const base = defaultDisplaySettings(), detail = displayStyles({ ...base, scale: 130, titleSize: 24 })
    expect(detail['--dock-title-size']).toBe('14px'); expect(detail['--dock-value-size']).toBe('18px')
    const dock = displayStyles({ ...base, dock: { ...base.dock, scale: 115, titleSize: 18, metaSize: 11, balanceSize: 30 } })
    expect(dock['--dock-title-size']).toBe('20.7px'); expect(dock['--dock-meta-size']).toBe('12.65px')
    expect(dock['--detail-font-heading']).toBe('16px'); expect(dock['--detail-font-body']).toBe('13px'); expect(mailContentScale(base)).toBe(100)
  })
  it('fills legacy dock settings and copies nested drafts without mutating saved values', () => {
    const base = defaultDisplaySettings(), copy = normalizeDisplaySettings(base); copy.dock.titleSize = 20
    expect(base.dock.titleSize).toBe(14)
    expect(normalizeDisplaySettings({ scale: 130 }).dock).toEqual(defaultDockFontSettings())
    expect(normalizeDockFontSettings({ scale: 500, valueSize: 3, balanceSize: 100 })).toEqual({ ...defaultDockFontSettings(), scale: 130, valueSize: 14, balanceSize: 36 })
  })
  it('keeps the statistics window font settings independent with their own defaults and ranges', () => {
    const base = defaultDisplaySettings()
    expect(base.usage).toEqual({ scale: 100, titleSize: 16, bodySize: 13, metaSize: 11 })
    expect(normalizeDisplaySettings({ usage: { scale: 500, titleSize: 0, bodySize: 99, metaSize: 99 } }).usage).toEqual({ scale: 160, titleSize: 12, bodySize: 22, metaSize: 18 })
    expect(normalizeUsageFontSettings({ scale: 70, titleSize: 30, bodySize: 5, metaSize: 5 })).toEqual({ scale: 80, titleSize: 26, bodySize: 10, metaSize: 9 })
    const styles = displayStyles({ ...base, usage: { scale: 150, titleSize: 20, bodySize: 14, metaSize: 10 } })
    expect(styles['--usage-font-title']).toBe('30px')
    expect(styles['--usage-font-body']).toBe('21px')
    expect(styles['--usage-font-meta']).toBe('15px')
    expect(usageFontStyles(defaultUsageFontSettings())['--usage-font-title']).toBe('16px')
  })
  it('commits saved settings and closes the editor only after persistence succeeds', async () => {
    const store = usePreviewStore(); store.displayEditorOpen = true; invoke.mockResolvedValue(undefined)
    await store.saveDisplaySettings({ ...defaultDisplaySettings(), scale: 130, mailWindow: 'large', usage: { scale: 160, titleSize: 22, bodySize: 16, metaSize: 12 } })
    expect(invoke).toHaveBeenCalledWith('settings_save', { settings: expect.objectContaining({ display: expect.objectContaining({ scale: 130, mailWindow: 'large', usage: { scale: 160, titleSize: 22, bodySize: 16, metaSize: 12 } }) }) })
    expect(store.settings.display.scale).toBe(130); expect(store.displayEditorOpen).toBe(false)
  })
  it('retains the saved settings and editor on persistence failure', async () => {
    const store = usePreviewStore(); store.displayEditorOpen = true; invoke.mockRejectedValue('无法写入设置')
    await expect(store.saveDisplaySettings({ ...defaultDisplaySettings(), scale: 130 })).rejects.toBe('无法写入设置')
    expect(store.settings.display).toEqual(defaultDisplaySettings()); expect(store.displayEditorOpen).toBe(true)
  })
  it('exposes the statistics font section without changing the mail or dock entries', () => {
    const read = (path: string) => readFileSync(new URL(`../src/${path}`, import.meta.url), 'utf8')
    const settings = read('components/SettingsPanel.vue')
    const dialog = read('components/DisplaySettingsDialog.vue')
    expect(settings).toContain('统计窗口字号')
    expect(settings).toContain("openDisplayEditor('usage')")
    expect(settings).toContain('字体与邮件窗口')
    expect(settings).toContain('吸附面板字体')
    expect(dialog).toContain('USAGE_FONT_PRESETS')
    expect(dialog).toContain('<UsageFontPreview')
    expect(dialog).toContain('defaultUsageFontSettings')
  })
})
