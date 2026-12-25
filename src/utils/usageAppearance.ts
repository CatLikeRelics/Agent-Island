import type { Theme } from '../types/quota'
import { defaultUsageFontSettings, normalizeUsageFontSettings, type UsageFontSettings } from './display'

export interface UsageAppearance {
  theme: Theme
  fonts: UsageFontSettings
}

const themes: Theme[] = ['glass', 'dark', 'light', 'gradient']

function record(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null ? value as Record<string, unknown> : undefined
}

export function defaultUsageAppearance(): UsageAppearance {
  return { theme: 'glass', fonts: defaultUsageFontSettings() }
}

/**
 * Defensive adapter for `usage_stats_appearance`. A missing or malformed theme
 * or font value falls back to the same defaults used by the settings editor.
 */
export function normalizeUsageAppearance(value: unknown): UsageAppearance {
  const defaults = defaultUsageAppearance()
  const root = record(value)
  const fonts = record(root?.fonts)
  const theme = typeof root?.theme === 'string' && themes.includes(root.theme as Theme) ? root.theme as Theme : defaults.theme
  return {
    theme,
    fonts: normalizeUsageFontSettings(fonts ? {
      scale: typeof fonts.scale === 'number' ? fonts.scale : undefined,
      titleSize: typeof fonts.titleSize === 'number' ? fonts.titleSize : undefined,
      bodySize: typeof fonts.bodySize === 'number' ? fonts.bodySize : undefined,
      metaSize: typeof fonts.metaSize === 'number' ? fonts.metaSize : undefined,
    } : null),
  }
}
