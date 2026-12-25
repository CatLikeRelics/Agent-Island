import type { UsageDailyDecrease, UsageDailyTokens } from '../types/usageStats'
import { currencySymbol } from './quota'
import { formatTokenCount } from './usageStats'

const DAY_MS = 86_400_000
const MAX_DECIMAL_LENGTH = 64
const weekdayNames = ['周日', '周一', '周二', '周三', '周四', '周五', '周六']

export interface ChartSegment { value: number; color: string; label: string }
export interface ChartBar {
  key: string
  label: string
  title: string
  total: number
  totalText: string
  segments: ChartSegment[]
}
export interface ChartLegend { label: string; color: string }

export interface CalendarDay {
  date: string
  value: number
  sampled: boolean
  level: number
  label: string
  title: string
  detail: string
}

export interface CalendarWeek {
  key: string
  monthLabel?: string
  days: (CalendarDay | null)[]
}

export interface CalendarMonthLabel { label: string; column: number }

export interface CalendarModel {
  weeks: CalendarWeek[]
  months: CalendarMonthLabel[]
  max: number
  minDate: string
  maxDate: string
  sampledDays: number
}

export interface CalendarWindow { start: string; end: string }

/** Fixed local-natural-day window ending today, used by every calendar view. */
export function usageWindowEndingToday(days = 365, today = new Date()): CalendarWindow {
  const end = new Date(today.getFullYear(), today.getMonth(), today.getDate())
  const count = Math.max(1, Math.floor(days))
  return { start: dateKey(addDays(end, -(count - 1))), end: dateKey(end) }
}

export function filterDailyWindow<T extends { date: string }>(items: readonly T[], window: CalendarWindow): T[] {
  return items.filter(item => item.date >= window.start && item.date <= window.end)
}

function pad(value: number): string { return String(value).padStart(2, '0') }

export function dateKey(date: Date): string { return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}` }

export function parseDateKey(value: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value)
  if (!match) return null
  const year = Number(match[1]), month = Number(match[2]), day = Number(match[3])
  const date = new Date(year, month - 1, day)
  return date.getFullYear() === year && date.getMonth() === month - 1 && date.getDate() === day ? date : null
}

export function addDays(date: Date, amount: number): Date {
  const next = new Date(date.getFullYear(), date.getMonth(), date.getDate())
  next.setDate(next.getDate() + amount)
  return next
}

/** Monday-first week start, matching the chart's 7-row calendar. */
export function startOfWeek(date: Date): Date {
  return addDays(date, -((date.getDay() + 6) % 7))
}

export function formatDateShort(date: Date): string { return `${date.getMonth() + 1}月${date.getDate()}日` }
export function formatDateFull(date: Date): string { return `${formatDateShort(date)} ${weekdayNames[date.getDay()]}` }
export function weekKey(date: Date): string { return dateKey(startOfWeek(date)) }

export function formatWeekRange(start: Date, end: Date = addDays(start, 6)): string {
  if (start.getFullYear() !== end.getFullYear()) return `${start.getFullYear()}年${formatDateShort(start)}–${end.getFullYear()}年${formatDateShort(end)}`
  if (start.getMonth() === end.getMonth()) return `${start.getMonth() + 1}月${start.getDate()}日–${end.getDate()}日`
  return `${formatDateShort(start)}–${formatDateShort(end)}`
}

export function heatLevel(value: number, max: number): number {
  if (!Number.isFinite(value) || value <= 0) return 0
  if (!Number.isFinite(max) || max <= 0) return 1
  return Math.min(4, Math.max(1, Math.ceil((value / max) * 4)))
}

export interface DecimalValue { sign: -1 | 1; units: bigint; scale: number }

/** Exact decimal parsing used for money; it never passes the value through Number. */
export function parseDecimal(value: string | null | undefined): DecimalValue | null {
  if (typeof value !== 'string') return null
  const text = value.trim()
  if (!text || text.length > MAX_DECIMAL_LENGTH) return null
  const match = /^([+-]?)(\d+)(?:\.(\d+))?$/.exec(text)
  if (!match) return null
  const fraction = match[3] ?? ''
  const units = BigInt(`${match[2]}${fraction}`)
  return { sign: match[1] === '-' && units !== 0n ? -1 : 1, units, scale: fraction.length }
}

export function addDecimal(a: DecimalValue, b: DecimalValue): DecimalValue {
  const scale = Math.max(a.scale, b.scale)
  const left = a.units * 10n ** BigInt(scale - a.scale) * BigInt(a.sign)
  const right = b.units * 10n ** BigInt(scale - b.scale) * BigInt(b.sign)
  const sum = left + right
  return { sign: sum < 0n ? -1 : 1, units: sum < 0n ? -sum : sum, scale }
}

export function formatDecimal(value: DecimalValue, minFraction = 2): string {
  const scale = Math.max(minFraction, value.scale)
  const units = value.units * 10n ** BigInt(scale - value.scale)
  const divisor = 10n ** BigInt(scale)
  const integer = (units / divisor).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',')
  let fraction = (units % divisor).toString().padStart(scale, '0')
  while (fraction.length > minFraction && fraction.endsWith('0')) fraction = fraction.slice(0, -1)
  return `${value.sign < 0 ? '-' : ''}${integer}${fraction ? `.${fraction}` : ''}`
}

/** Geometry-only conversion. Labels must use formatDecimal instead. */
export function decimalMapping(value: DecimalValue): number {
  const divisor = 10n ** BigInt(value.scale)
  const integer = value.units / divisor
  const fraction = Number(value.units % divisor) / 10 ** value.scale
  return Number(integer) * value.sign + fraction * value.sign
}

export function moneyDecimalText(currency: string, value: DecimalValue): string {
  return `${currencySymbol(currency)}${formatDecimal(value)}`
}

export function compareDecimal(a: DecimalValue, b: DecimalValue): number {
  const scale = Math.max(a.scale, b.scale)
  const left = a.units * 10n ** BigInt(scale - a.scale) * BigInt(a.sign)
  const right = b.units * 10n ** BigInt(scale - b.scale) * BigInt(b.sign)
  return left < right ? -1 : left > right ? 1 : 0
}

/** Peak of the daily decreases for one currency, kept separate from weekly totals. */
export function dailyDecreasePeak(currency: string, daily: readonly UsageDailyDecrease[]): { value: DecimalValue; text: string } | null {
  let peak: DecimalValue | null = null
  for (const day of daily) {
    if (day.currency !== currency) continue
    const parsed = parseDecimal(day.decrease)
    if (!parsed) continue
    if (!peak || compareDecimal(parsed, peak) > 0) peak = parsed
  }
  return peak ? { value: peak, text: moneyDecimalText(currency, peak) } : null
}

function calendarDay(date: Date, value: number, sampled: boolean, detail: string): CalendarDay {
  return {
    date: dateKey(date), value, sampled, level: -1, label: formatDateFull(date),
    title: `${formatDateFull(date)} · ${detail}`, detail,
  }
}

export interface CalendarOptions {
  /** Fixed inclusive window. Without it the calendar follows the data range. */
  window?: CalendarWindow
  unsampledDetail?: string
}

/**
 * Builds a Monday-first calendar. Missing dates inside the window stay
 * unsampled placeholders instead of becoming zero, so sparse or empty data
 * still renders the full geometry without inventing observations.
 */
export function buildCalendar(days: readonly CalendarDay[], options: CalendarOptions = {}): CalendarModel {
  const unsampledDetail = options.unsampledDetail ?? '当天没有可比较的采样'
  const valid = [...new Map(days.map(day => [day.date, day])).values()]
    .map(day => ({ day, date: parseDateKey(day.date) }))
    .filter((entry): entry is { day: CalendarDay; date: Date } => entry.date !== null)
    .sort((a, b) => a.day.date.localeCompare(b.day.date))
  const windowStart = options.window ? parseDateKey(options.window.start) : null
  const windowEnd = options.window ? parseDateKey(options.window.end) : null
  const first = windowStart ?? valid[0]?.date
  const last = windowEnd ?? valid[valid.length - 1]?.date
  if (!first || !last || first > last) return { weeks: [], months: [], max: 0, minDate: '', maxDate: '', sampledDays: 0 }

  const firstKey = dateKey(first), lastKey = dateKey(last)
  const inWindow = valid.filter(entry => entry.day.date >= firstKey && entry.day.date <= lastKey)
  const byDate = new Map(inWindow.map(entry => [entry.day.date, entry.day]))
  const max = inWindow.reduce((peak, entry) => entry.day.sampled ? Math.max(peak, entry.day.value) : peak, 0)
  const gridStart = startOfWeek(first)
  const gridEnd = addDays(startOfWeek(last), 6)
  const weeks: CalendarWeek[] = []
  const months: CalendarMonthLabel[] = []
  let labelledMonth = -1
  for (let cursor = gridStart, column = 0; cursor <= gridEnd; cursor = addDays(cursor, 7), column++) {
    const cellDays: (CalendarDay | null)[] = []
    for (let offset = 0; offset < 7; offset++) {
      const date = addDays(cursor, offset)
      if (date < first || date > last) { cellDays.push(null); continue }
      const existing = byDate.get(dateKey(date))
      if (existing) {
        cellDays.push({ ...existing, level: existing.sampled ? heatLevel(existing.value, max) : -1 })
      } else {
        const missing = calendarDay(date, 0, false, unsampledDetail)
        cellDays.push({ ...missing, title: `${formatDateFull(date)} · 未采样`, detail: unsampledDetail })
      }
    }
    weeks.push({ key: dateKey(cursor), days: cellDays })
    const visible = cellDays.find((day): day is CalendarDay => day !== null)
    const month = visible ? Number(visible.date.slice(5, 7)) : cursor.getMonth() + 1
    if (month !== labelledMonth) {
      months.push({ label: `${month}月`, column })
      labelledMonth = month
    }
  }
  return {
    weeks, months, max, minDate: firstKey, maxDate: lastKey,
    sampledDays: inWindow.filter(entry => entry.day.sampled).length,
  }
}

export function codexCalendarDays(daily: readonly UsageDailyTokens[]): CalendarDay[] {
  return daily.map(day => {
    const date = parseDateKey(day.date)
    const label = date ? formatDateFull(date) : day.date
    const detail = `输入 ${formatTokenCount(day.inputTokens)} · 输出 ${formatTokenCount(day.outputTokens)} · 总计 ${formatTokenCount(day.totalTokens)}`
    return { date: day.date, value: day.totalTokens, sampled: true, level: 0, label, title: `${label} · ${detail}`, detail }
  })
}

export function deepseekCalendarDays(currency: string, daily: readonly UsageDailyDecrease[]): CalendarDay[] {
  return daily.filter(day => day.currency === currency).map(day => {
    const date = parseDateKey(day.date)
    const label = date ? formatDateFull(date) : day.date
    const parsed = parseDecimal(day.decrease)
    const amount = parsed ? moneyDecimalText(currency, parsed) : `${currencySymbol(currency)}${day.decrease}`
    const detail = `余额下降估算 ${amount}`
    return { date: day.date, value: parsed ? decimalMapping(parsed) : 0, sampled: true, level: 0, label, title: `${label} · ${detail}`, detail }
  })
}

export interface WeeklyTokenBucket {
  key: string
  label: string
  title: string
  start: string
  end: string
  inputTokens: number
  outputTokens: number
  totalTokens: number
}

export function weeklyTokenBuckets(daily: readonly UsageDailyTokens[]): WeeklyTokenBucket[] {
  const buckets = new Map<string, WeeklyTokenBucket>()
  for (const day of daily) {
    const date = parseDateKey(day.date)
    if (!date) continue
    const start = startOfWeek(date), key = dateKey(start)
    const bucket = buckets.get(key) ?? {
      key, label: formatWeekRange(start), start: day.date, end: day.date,
      title: formatWeekRange(start), inputTokens: 0, outputTokens: 0, totalTokens: 0,
    }
    bucket.inputTokens += day.inputTokens
    bucket.outputTokens += day.outputTokens
    bucket.totalTokens += day.totalTokens
    if (day.date < bucket.start) bucket.start = day.date
    if (day.date > bucket.end) bucket.end = day.date
    buckets.set(key, bucket)
  }
  return [...buckets.values()].sort((a, b) => a.key.localeCompare(b.key)).map(bucket => {
    const start = parseDateKey(bucket.start)
    const label = start ? formatWeekRange(startOfWeek(start)) : bucket.label
    return { ...bucket, label, title: `${label} · 输入 ${formatTokenCount(bucket.inputTokens)} · 输出 ${formatTokenCount(bucket.outputTokens)} · 总计 ${formatTokenCount(bucket.totalTokens)}` }
  })
}

export interface WeeklyMoneyBucket {
  key: string
  label: string
  title: string
  start: string
  end: string
  total: DecimalValue
  totalText: string
  mapping: number
}

export function weeklyMoneyBuckets(currency: string, daily: readonly UsageDailyDecrease[]): WeeklyMoneyBucket[] {
  const buckets = new Map<string, { key: string; start: string; end: string; total: DecimalValue }>()
  for (const day of daily) {
    if (day.currency !== currency) continue
    const parsed = parseDecimal(day.decrease)
    const date = parseDateKey(day.date)
    if (!parsed || !date) continue
    const key = dateKey(startOfWeek(date))
    const bucket = buckets.get(key) ?? { key, start: day.date, end: day.date, total: { sign: 1, units: 0n, scale: 2 } }
    bucket.total = addDecimal(bucket.total, parsed)
    if (day.date < bucket.start) bucket.start = day.date
    if (day.date > bucket.end) bucket.end = day.date
    buckets.set(key, bucket)
  }
  return [...buckets.values()].sort((a, b) => a.key.localeCompare(b.key)).map(bucket => {
    const weekStart = parseDateKey(bucket.key)
    const label = weekStart ? formatWeekRange(weekStart) : bucket.key
    const totalText = moneyDecimalText(currency, bucket.total)
    return {
      key: bucket.key, label, start: bucket.start, end: bucket.end, total: bucket.total,
      totalText, mapping: decimalMapping(bucket.total), title: `${label} · 余额下降估算 ${totalText}`,
    }
  })
}

export interface CumulativePoint { key: string; label: string; value: number; totalText: string }

export function cumulativeTokenPoints(weekly: readonly WeeklyTokenBucket[]): { points: CumulativePoint[]; total: number; totalText: string } {
  let total = 0
  const points = weekly.map(bucket => {
    total += bucket.totalTokens
    return { key: bucket.key, label: bucket.label, value: total, totalText: formatTokenCount(total) }
  })
  return { points, total, totalText: formatTokenCount(total) }
}

export function cumulativeMoneyPoints(currency: string, weekly: readonly WeeklyMoneyBucket[]): { points: CumulativePoint[]; total: DecimalValue; totalText: string; mapping: number } {
  let total: DecimalValue = { sign: 1, units: 0n, scale: 2 }
  const points = weekly.map(bucket => {
    total = addDecimal(total, bucket.total)
    return { key: bucket.key, label: bucket.label, value: decimalMapping(total), totalText: moneyDecimalText(currency, total) }
  })
  return { points, total, totalText: moneyDecimalText(currency, total), mapping: decimalMapping(total) }
}

export function dateSpanText(first: string, last: string): string {
  const start = parseDateKey(first), end = parseDateKey(last)
  if (!start || !end) return ''
  const startYear = start.getFullYear(), endYear = end.getFullYear()
  return startYear === endYear
    ? `${startYear}年${formatDateShort(start)}–${formatDateShort(end)}`
    : `${startYear}年${formatDateShort(start)}–${endYear}年${formatDateShort(end)}`
}

export function daysBetween(first: string, last: string): number {
  const start = parseDateKey(first), end = parseDateKey(last)
  return start && end ? Math.round((end.getTime() - start.getTime()) / DAY_MS) + 1 : 0
}
