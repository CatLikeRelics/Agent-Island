import type { MoneyQuota, PeriodQuota } from '../types/quota'
import type { UsageCodex, UsageDailyDecrease, UsageDailyTokens, UsageDeepSeek, UsageDeepSeekChange, UsageStats, UsageTokens } from '../types/usageStats'
import { currencySymbol, moneyParts, normalizePercent, quotaTone, resetText } from './quota'

const decimalPattern = /^\d+(?:\.\d+)?$/
const datePattern = /^(\d{4})-(\d{2})-(\d{2})$/

function record(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null ? value as Record<string, unknown> : undefined
}

function text(value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined
  const trimmed = value.trim()
  return trimmed || undefined
}

function count(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? value : null
}

function amount(value: unknown): string | null {
  return typeof value === 'string' && decimalPattern.test(value.trim()) ? value.trim() : null
}

export function usageDate(value: unknown): string | null {
  if (typeof value !== 'string') return null
  const match = datePattern.exec(value.trim())
  if (!match) return null
  const year = Number(match[1]), month = Number(match[2]), day = Number(match[3])
  const date = new Date(year, month - 1, day)
  return date.getFullYear() === year && date.getMonth() === month - 1 && date.getDate() === day ? value.trim() : null
}

function normalizeDailyTokens(value: unknown): UsageDailyTokens | null {
  const raw = record(value)
  if (!raw) return null
  const date = usageDate(raw.date)
  const inputTokens = count(raw.inputTokens)
  const outputTokens = count(raw.outputTokens)
  if (!date || inputTokens === null || outputTokens === null) return null
  return { date, inputTokens, outputTokens, totalTokens: count(raw.totalTokens) ?? inputTokens + outputTokens }
}

function normalizeDailyDecrease(value: unknown): UsageDailyDecrease | null {
  const raw = record(value)
  if (!raw) return null
  const date = usageDate(raw.date)
  const currency = text(raw.currency)
  const decrease = amount(raw.decrease)
  return date && currency && decrease ? { date, currency, decrease } : null
}

function uniqueByDate<T extends { date: string }>(items: T[]): T[] {
  const byDate = new Map<string, T>()
  for (const item of items) byDate.set(item.date, item)
  return [...byDate.values()].sort((a, b) => a.date.localeCompare(b.date))
}

function normalizeTokens(value: unknown): UsageTokens | null {
  const raw = record(value)
  if (!raw) return null
  const inputTokens = count(raw.inputTokens)
  const outputTokens = count(raw.outputTokens)
  if (inputTokens === null || outputTokens === null) return null
  // `totalTokens` is part of the contract, but tolerating an omitted total keeps
  // the readable input/output data visible instead of dropping the section.
  return { inputTokens, outputTokens, totalTokens: count(raw.totalTokens) ?? inputTokens + outputTokens }
}

function normalizePeriod(value: unknown): PeriodQuota | null {
  const raw = record(value)
  if (!raw) return null
  const key = text(raw.key)
  const label = text(raw.label)
  if (!key || !label) return null
  const remainingPercent = normalizePercent(raw.remainingPercent)
  const resetAt = text(raw.resetAt)
  return { kind: 'period', key, label, remainingPercent, ...(resetAt ? { resetAt } : {}) }
}

function normalizeMoney(value: unknown): MoneyQuota | null {
  const raw = record(value)
  if (!raw) return null
  const currency = text(raw.currency)
  if (!currency) return null
  const grantedBalance = amount(raw.grantedBalance)
  const toppedUpBalance = amount(raw.toppedUpBalance)
  return {
    kind: 'money',
    currency,
    balance: amount(raw.balance),
    ...(grantedBalance !== null ? { grantedBalance } : {}),
    ...(toppedUpBalance !== null ? { toppedUpBalance } : {}),
  }
}

function normalizeChange(value: unknown): UsageDeepSeekChange | null {
  const raw = record(value)
  if (!raw) return null
  const currency = text(raw.currency)
  const decrease = amount(raw.decrease)
  const from = text(raw.from)
  const to = text(raw.to)
  if (!currency || !decrease || !from || !to || Number(decrease) <= 0) return null
  return { currency, decrease, from, to }
}

/**
 * Defensive adapter for the Rust payload. It never invents numbers: missing or
 * malformed token data stays `null`, and missing arrays become empty lists.
 */
export function normalizeUsageStats(value: unknown): UsageStats {
  const root = record(value) ?? {}
  const codexRaw = record(root.codex) ?? {}
  const deepseekRaw = record(root.deepseek) ?? {}
  const codexError = text(codexRaw.error)
  const coverageNote = text(codexRaw.coverageNote)
  const deepseekError = text(deepseekRaw.error)
  const observedAt = text(deepseekRaw.observedAt)
  const codex: UsageCodex = {
    tokens: normalizeTokens(codexRaw.tokens),
    periods: Array.isArray(codexRaw.periods)
      ? codexRaw.periods.map(normalizePeriod).filter((period): period is PeriodQuota => period !== null)
      : [],
    daily: uniqueByDate(Array.isArray(codexRaw.daily)
      ? codexRaw.daily.map(normalizeDailyTokens).filter((day): day is UsageDailyTokens => day !== null)
      : []),
    ...(coverageNote ? { coverageNote } : {}),
    ...(codexError ? { error: codexError } : {}),
  }
  const deepseek: UsageDeepSeek = {
    balances: Array.isArray(deepseekRaw.balances)
      ? deepseekRaw.balances.map(normalizeMoney).filter((balance): balance is MoneyQuota => balance !== null)
      : [],
    changes: Array.isArray(deepseekRaw.changes)
      ? deepseekRaw.changes.map(normalizeChange).filter((change): change is UsageDeepSeekChange => change !== null)
      : [],
    daily: Array.isArray(deepseekRaw.daily)
      ? deepseekRaw.daily.map(normalizeDailyDecrease).filter((day): day is UsageDailyDecrease => day !== null)
        .sort((a, b) => a.date.localeCompare(b.date) || a.currency.localeCompare(b.currency))
      : [],
    ...(observedAt ? { observedAt } : {}),
    ...(deepseekError ? { error: deepseekError } : {}),
  }
  return { codex, deepseek }
}

export function hasTokenData(value: UsageTokens | null | undefined): value is UsageTokens {
  return value !== null && value !== undefined
    && Number.isFinite(value.inputTokens)
    && Number.isFinite(value.outputTokens)
    && Number.isFinite(value.totalTokens)
}

/**
 * Converts a remaining percentage into the used percentage. A missing value is
 * unknown, not zero, so it stays `null` and is rendered as an em dash.
 */
export function usedPercent(remainingPercent: number | null | undefined): number | null {
  const remaining = normalizePercent(remainingPercent)
  return remaining === null ? null : Math.round((100 - remaining) * 10) / 10
}

export function usedPercentText(value: number | null): string {
  if (value === null) return '—'
  return `${Number.isInteger(value) ? value : value.toFixed(1)}%`
}

export interface PeriodUsageRow {
  key: string
  label: string
  remainingPercent: number | null
  usedPercent: number | null
  usedText: string
  resetLabel: string
  tone: ReturnType<typeof quotaTone>
}

export function periodUsageRows(periods: readonly PeriodQuota[] | null | undefined): PeriodUsageRow[] {
  return (periods ?? []).map(period => {
    const used = usedPercent(period.remainingPercent)
    return {
      key: period.key,
      label: period.label,
      remainingPercent: normalizePercent(period.remainingPercent),
      usedPercent: used,
      usedText: usedPercentText(used),
      resetLabel: resetText(period.resetAt),
      tone: quotaTone(period.remainingPercent),
    }
  })
}

export function formatTokenCount(value: number | null | undefined): string {
  if (typeof value !== 'number' || !Number.isFinite(value)) return '—'
  return new Intl.NumberFormat('zh-CN', { maximumFractionDigits: 0 }).format(value)
}

export function formatUsageTimestamp(value?: string): string {
  if (!value) return '—'
  const time = Date.parse(value)
  if (!Number.isFinite(time)) return '—'
  return new Intl.DateTimeFormat('zh-CN', {
    year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false, hourCycle: 'h23',
  }).format(new Date(time))
}

export function moneyText(currency: string, value: string | null | undefined): string {
  const parts = moneyParts(value)
  return parts.whole === '—' ? '—' : `${currencySymbol(currency)}${parts.whole}${parts.fraction}`
}
