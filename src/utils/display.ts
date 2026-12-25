import type { Size } from '../types/quota'

export type MailWindowPreset = 'compact' | 'standard' | 'spacious' | 'large'
export interface DockFontSettings { scale: number; titleSize: number; bodySize: number; metaSize: number; valueSize: number; balanceSize: number }
export interface UsageFontSettings { scale: number; titleSize: number; bodySize: number; metaSize: number }
export interface DisplaySettings { scale: number; titleSize: number; bodySize: number; metaSize: number; mailWindow: MailWindowPreset; dock: DockFontSettings; usage: UsageFontSettings }
export const MAIL_WINDOW_PRESETS: Array<Size & { id: MailWindowPreset; label: string }> = [
  { id: 'compact', label: '紧凑', width: 760, height: 520 },
  { id: 'standard', label: '标准', width: 900, height: 600 },
  { id: 'spacious', label: '宽敞', width: 1100, height: 760 },
  { id: 'large', label: '超大', width: 1500, height: 1000 },
]
export const FONT_PRESETS = [{ label: '标准', scale: 100 }, { label: '舒适', scale: 115 }, { label: '大字', scale: 130 }]
export const USAGE_FONT_PRESETS = [{ label: '紧凑', scale: 80 }, { label: '标准', scale: 100 }, { label: '大字', scale: 130 }, { label: '特大', scale: 160 }]
const bounded = (input: unknown, fallback: number, min: number, max: number) => typeof input === 'number' && Number.isFinite(input) ? Math.min(max, Math.max(min, Math.round(input))) : fallback
export function defaultDockFontSettings(): DockFontSettings { return { scale: 100, titleSize: 14, bodySize: 11, metaSize: 9, valueSize: 18, balanceSize: 26 } }
export function defaultUsageFontSettings(): UsageFontSettings { return { scale: 100, titleSize: 16, bodySize: 13, metaSize: 11 } }
export function normalizeUsageFontSettings(value?: Partial<UsageFontSettings> | null): UsageFontSettings {
  const defaults = defaultUsageFontSettings()
  return {
    scale: bounded(value?.scale, defaults.scale, 80, 160), titleSize: bounded(value?.titleSize, defaults.titleSize, 12, 26),
    bodySize: bounded(value?.bodySize, defaults.bodySize, 10, 22), metaSize: bounded(value?.metaSize, defaults.metaSize, 9, 18),
  }
}
export function normalizeDockFontSettings(value?: Partial<DockFontSettings> | null): DockFontSettings {
  const defaults = defaultDockFontSettings()
  return {
    scale: bounded(value?.scale, defaults.scale, 100, 130), titleSize: bounded(value?.titleSize, defaults.titleSize, 12, 22),
    bodySize: bounded(value?.bodySize, defaults.bodySize, 10, 18), metaSize: bounded(value?.metaSize, defaults.metaSize, 8, 14),
    valueSize: bounded(value?.valueSize, defaults.valueSize, 14, 26), balanceSize: bounded(value?.balanceSize, defaults.balanceSize, 20, 36),
  }
}
export function defaultDisplaySettings(): DisplaySettings { return { scale: 100, titleSize: 16, bodySize: 13, metaSize: 11, mailWindow: 'standard', dock: defaultDockFontSettings(), usage: defaultUsageFontSettings() } }
export function normalizeDisplaySettings(value?: Partial<DisplaySettings> | null): DisplaySettings {
  const defaults = defaultDisplaySettings()
  return {
    scale: bounded(value?.scale, defaults.scale, 100, 130), titleSize: bounded(value?.titleSize, defaults.titleSize, 12, 24),
    bodySize: bounded(value?.bodySize, defaults.bodySize, 10, 20), metaSize: bounded(value?.metaSize, defaults.metaSize, 9, 16),
    mailWindow: MAIL_WINDOW_PRESETS.some(preset => preset.id === value?.mailWindow) ? value!.mailWindow! : defaults.mailWindow,
    dock: normalizeDockFontSettings(value?.dock), usage: normalizeUsageFontSettings(value?.usage),
  }
}
export function mailWindowSize(value: MailWindowPreset): Size { const preset = MAIL_WINDOW_PRESETS.find(preset => preset.id === value) ?? MAIL_WINDOW_PRESETS[1]!; return { width: preset.width, height: preset.height } }
export function displayStyles(value: DisplaySettings): Record<string, string> {
  const settings = normalizeDisplaySettings(value), ratio = settings.scale / 100
  const px = (size: number) => `${Math.round(size * ratio * 100) / 100}px`
  return {
    '--detail-font-heading': px(settings.titleSize), '--detail-font-provider': px(settings.titleSize),
    '--detail-font-body': px(settings.bodySize), '--detail-font-meta': px(settings.metaSize), '--detail-font-value': px(settings.bodySize + 2),
    '--detail-font-balance': px(34), '--detail-font-fraction': px(24), '--detail-font-ring-label': px(10),
    ...dockFontStyles(settings.dock), ...usageFontStyles(settings.usage), '--display-scale': String(ratio),
    '--mail-reader-width': `${mailWindowSize(settings.mailWindow).width}px`, '--mail-reader-height': `${mailWindowSize(settings.mailWindow).height}px`,
  }
}
export function dockFontStyles(value: DockFontSettings): Record<string, string> {
  const settings = normalizeDockFontSettings(value), ratio = settings.scale / 100
  const px = (size: number) => `${Math.round(size * ratio * 100) / 100}px`
  return {
    '--dock-title-size': px(settings.titleSize), '--dock-heading-size': px(settings.titleSize - 2),
    '--dock-body-size': px(settings.bodySize), '--dock-meta-size': px(settings.metaSize), '--dock-small-size': px(settings.metaSize - 1),
    '--dock-value-size': px(settings.valueSize), '--dock-balance-size': px(settings.balanceSize),
    '--dock-fraction-size': px(settings.balanceSize - 3), '--dock-currency-size': px(settings.valueSize - 1),
    '--dock-long-balance-size': px(settings.balanceSize - 5), '--dock-long-fraction-size': px(settings.balanceSize - 9),
    '--dock-long-currency-size': px(settings.valueSize - 4), '--dock-code-size': px(28),
  }
}
export function usageFontStyles(value: UsageFontSettings): Record<string, string> {
  const settings = normalizeUsageFontSettings(value), ratio = settings.scale / 100
  const px = (size: number) => `${Math.round(size * ratio * 100) / 100}px`
  return {
    '--usage-font-title': px(settings.titleSize), '--usage-font-body': px(settings.bodySize),
    '--usage-font-meta': px(settings.metaSize), '--usage-font-scale': String(ratio),
  }
}
export function mailContentScale(value: DisplaySettings) { const settings = normalizeDisplaySettings(value); return settings.scale * settings.bodySize / 13 }
