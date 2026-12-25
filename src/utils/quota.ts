import type { PeriodQuota } from '../types/quota'

export function normalizePercent(value: unknown): number | null {
  if (typeof value !== 'number' || !Number.isFinite(value)) return null
  return Math.min(100, Math.max(0, value))
}

export function percentText(value: unknown): string {
  const normalized = normalizePercent(value)
  return normalized === null ? '—' : `${Math.round(normalized)}%`
}

export function findPeriod(periods: PeriodQuota[], key: string): number | null {
  return normalizePercent(periods.find((period) => period.key === key)?.remainingPercent)
}

export function quotaTone(value: unknown): 'good' | 'warning' | 'danger' | 'muted' {
  const normalized = normalizePercent(value)
  if (normalized === null) return 'muted'
  if (normalized <= 10) return 'danger'
  if (normalized <= 25) return 'warning'
  return 'good'
}

// Never round a currency string through Number; preserve the adapter's decimal value.
export function moneyParts(value: string | null | undefined): { whole: string; fraction: string } {
  if (!value || !/^-?\d+(\.\d+)?$/.test(value)) return { whole: '—', fraction: '' }
  const [integer = '0', fraction = '00'] = value.split('.')
  return {
    whole: integer.replace(/\B(?=(\d{3})+(?!\d))/g, ','),
    fraction: `.${fraction.padEnd(2, '0')}`,
  }
}

export function currencySymbol(currency = 'CNY'): string {
  return ({ CNY: '¥', USD: '$', EUR: '€' } as Record<string, string>)[currency] ?? `${currency} `
}

export function resetText(resetAt?: string): string {
  if (!resetAt || !Number.isFinite(Date.parse(resetAt))) return '重置时间未知'
  return `${new Intl.DateTimeFormat('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false }).format(new Date(resetAt))} 重置`
}
