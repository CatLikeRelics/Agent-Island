import { readFileSync } from 'node:fs'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { formatTokenCount, formatUsageTimestamp, hasTokenData, moneyText, normalizeUsageStats, periodUsageRows, usedPercent, usedPercentText } from '../src/utils/usageStats'
import { addDecimal, buildCalendar, codexCalendarDays, compareDecimal, cumulativeMoneyPoints, cumulativeTokenPoints, dailyDecreasePeak, dateSpanText, deepseekCalendarDays, filterDailyWindow, formatDecimal, parseDecimal, usageWindowEndingToday, weeklyMoneyBuckets, weeklyTokenBuckets } from '../src/utils/usageCharts'
import { normalizeUsageAppearance } from '../src/utils/usageAppearance'
import { normalizeUsageFontSettings, usageFontStyles } from '../src/utils/display'
import { useUsageStats } from '../src/composables/useUsageStats'
import { useUsageStatsEntry } from '../src/composables/useUsageStatsEntry'
import { useUsageStatsWindow } from '../src/composables/useUsageStatsWindow'

const bridge = vi.hoisted(() => ({ desktop: true, invoke: vi.fn() }))
vi.mock('../src/desktop/bridge', () => ({
  get isDesktop() { return bridge.desktop },
  invoke: bridge.invoke,
  errorText: (error: unknown) => typeof error === 'string' ? error : error instanceof Error ? error.message : '操作失败，请稍后重试',
}))

const payload = {
  codex: {
    tokens: { inputTokens: 1_200, outputTokens: 3_400, totalTokens: 4_600 },
    periods: [
      { kind: 'period', key: 'week', label: '本周', remainingPercent: null, resetAt: '2026-07-01T00:00:00Z' },
      { kind: 'period', key: 'fiveHour', label: '5 小时', remainingPercent: 72, resetAt: '2026-06-30T09:00:00Z' },
    ],
    daily: [
      { date: '2026-06-30', inputTokens: 100, outputTokens: 50, totalTokens: 150 },
      { date: '2026-06-29', inputTokens: 10, outputTokens: 5, totalTokens: 15 },
    ],
  },
  deepseek: {
    balances: [
      { kind: 'money', currency: 'CNY', balance: '128.50', grantedBalance: '28.50', toppedUpBalance: '100.00' },
      { kind: 'money', currency: 'USD', balance: '1.20', grantedBalance: '0.00', toppedUpBalance: '1.20' },
    ],
    changes: [
      { currency: 'CNY', decrease: '12.3400', from: '2026-06-30T01:00:00Z', to: '2026-06-30T02:00:00Z' },
      { currency: 'USD', decrease: '0.25', from: '2026-06-30T01:00:00Z', to: '2026-06-30T02:00:00Z' },
    ],
    daily: [
      { date: '2026-06-30', currency: 'CNY', decrease: '0.10' },
      { date: '2026-06-29', currency: 'CNY', decrease: '0.20' },
      { date: '2026-06-30', currency: 'USD', decrease: '0.25' },
      { date: '2026-06-28', currency: 'CNY', decrease: '0.00' },
    ],
    observedAt: '2026-06-30T02:00:00Z',
  },
}

beforeEach(() => {
  bridge.desktop = true
  bridge.invoke.mockReset()
})

describe('usage statistics data states', () => {
  it('normalizes token data, per-currency balances and observation windows', () => {
    const stats = normalizeUsageStats(payload)
    expect(stats.codex.tokens).toEqual({ inputTokens: 1_200, outputTokens: 3_400, totalTokens: 4_600 })
    expect(hasTokenData(stats.codex.tokens)).toBe(true)
    expect(stats.deepseek.balances.map(balance => balance.currency)).toEqual(['CNY', 'USD'])
    expect(stats.deepseek.balances[0]?.balance).toBe('128.50')
    expect(stats.deepseek.changes[0]).toEqual({ currency: 'CNY', decrease: '12.3400', from: '2026-06-30T01:00:00Z', to: '2026-06-30T02:00:00Z' })
    expect(stats.deepseek.observedAt).toBe('2026-06-30T02:00:00Z')
    expect(stats.codex.daily.map(day => day.date)).toEqual(['2026-06-29', '2026-06-30'])
    expect(stats.codex.daily[1]).toEqual({ date: '2026-06-30', inputTokens: 100, outputTokens: 50, totalTokens: 150 })
    expect(stats.deepseek.daily.map(day => `${day.date}-${day.currency}`)).toEqual(['2026-06-28-CNY', '2026-06-29-CNY', '2026-06-30-CNY', '2026-06-30-USD'])
  })

  it('treats a null remaining percentage as unknown instead of zero used', () => {
    const rows = periodUsageRows([
      { kind: 'period', key: 'week', label: '本周', remainingPercent: null },
      { kind: 'period', key: 'fiveHour', label: '5 小时', remainingPercent: 72 },
    ])
    expect(rows[0]?.usedPercent).toBeNull()
    expect(rows[0]?.usedText).toBe('—')
    expect(rows[1]?.usedPercent).toBe(28)
    expect(rows[1]?.usedText).toBe('28%')
    expect(usedPercentText(usedPercent(null))).toBe('—')
    expect(usedPercent(120)).toBe(0)
    expect(usedPercent(-10)).toBe(100)
  })

  it('renders reset times for period rows and keeps an unknown reset explicit', () => {
    const rows = periodUsageRows([
      { kind: 'period', key: 'week', label: '本周', remainingPercent: 50, resetAt: '2026-07-01T00:00:00Z' },
      { kind: 'period', key: 'fiveHour', label: '5 小时', remainingPercent: 20 },
    ])
    expect(rows[0]?.resetLabel).toContain('重置')
    expect(rows[1]?.resetLabel).toBe('重置时间未知')
  })

  it('preserves per-provider errors for the partial-failure state', () => {
    const stats = normalizeUsageStats({
      codex: { tokens: null, periods: [], error: '日志目录不可读' },
      deepseek: { balances: [{ kind: 'money', currency: 'CNY', balance: '3.20' }], changes: [], error: '部分账户读取失败' },
    })
    expect(stats.codex.error).toBe('日志目录不可读')
    expect(stats.deepseek.error).toBe('部分账户读取失败')
    expect(stats.codex.tokens).toBeNull()
    expect(stats.deepseek.balances).toHaveLength(1)
  })

  it('falls back safely on an empty or malformed payload without inventing numbers', () => {
    const empty = normalizeUsageStats(null)
    expect(empty.codex.tokens).toBeNull()
    expect(empty.codex.periods).toEqual([])
    expect(empty.codex.daily).toEqual([])
    expect(empty.deepseek.balances).toEqual([])
    expect(empty.deepseek.changes).toEqual([])
    expect(empty.deepseek.daily).toEqual([])

    const malformed = normalizeUsageStats({
      codex: { tokens: { inputTokens: 'nope', outputTokens: 2, totalTokens: 2 }, periods: [{ key: 'week' }], daily: [{ date: '2026-02-30', inputTokens: 1, outputTokens: 2, totalTokens: 3 }, { date: '2026-06-30', inputTokens: 1, outputTokens: 2, totalTokens: 3 }] },
      deepseek: { balances: [{ currency: '' }], changes: [{ currency: 'CNY', decrease: '0', from: 'a', to: 'b' }], daily: [{ date: '2026-06-30', currency: 'CNY', decrease: '-1' }, { date: '2026-06-30', currency: 'CNY', decrease: '0.00' }] },
    })
    expect(malformed.codex.tokens).toBeNull()
    expect(malformed.codex.periods).toEqual([])
    expect(malformed.codex.daily.map(day => day.date)).toEqual(['2026-06-30'])
    expect(malformed.deepseek.balances).toEqual([])
    expect(malformed.deepseek.changes).toEqual([])
    expect(malformed.deepseek.daily).toEqual([{ date: '2026-06-30', currency: 'CNY', decrease: '0.00' }])
  })

  it('distinguishes no logs (null tokens) from a real zero-token log', () => {
    const noLogs = normalizeUsageStats({ codex: { tokens: null, periods: [] }, deepseek: { balances: [], changes: [] } })
    expect(noLogs.codex.tokens).toBeNull()
    expect(hasTokenData(noLogs.codex.tokens)).toBe(false)

    const zero = normalizeUsageStats({ codex: { tokens: { inputTokens: 0, outputTokens: 0, totalTokens: 0 }, periods: [] }, deepseek: { balances: [], changes: [] } })
    expect(zero.codex.tokens).toEqual({ inputTokens: 0, outputTokens: 0, totalTokens: 0 })
    expect(hasTokenData(zero.codex.tokens)).toBe(true)
    expect(formatTokenCount(zero.codex.tokens?.totalTokens)).toBe('0')
  })

  it('formats token counts and money without losing the adapter decimal string', () => {
    expect(formatTokenCount(1_234_567)).toBe('1,234,567')
    expect(formatTokenCount(Number.NaN)).toBe('—')
    expect(moneyText('CNY', '128.5')).toBe('¥128.50')
    expect(moneyText('CNY', null)).toBe('—')
    expect(moneyText('USD', '12.3400')).toBe('$12.3400')
    expect(formatUsageTimestamp('not-a-date')).toBe('—')
    expect(formatUsageTimestamp('2026-06-30T02:00:00Z')).not.toBe('—')
  })
})

describe('usage chart data', () => {
  it('keeps zero and unsampled days distinct in a Monday-first calendar', () => {
    const calendar = buildCalendar(codexCalendarDays([
      { date: '2026-06-29', inputTokens: 10, outputTokens: 5, totalTokens: 15 },
      { date: '2026-07-01', inputTokens: 0, outputTokens: 0, totalTokens: 0 },
    ]))
    expect(calendar.weeks).toHaveLength(1)
    expect(calendar.months[0]).toEqual({ label: '6月', column: 0 })
    expect(calendar.weeks[0]?.days[0]).toMatchObject({ date: '2026-06-29', sampled: true, level: 4 })
    expect(calendar.weeks[0]?.days[1]).toMatchObject({ date: '2026-06-30', sampled: false, level: -1 })
    expect(calendar.weeks[0]?.days[2]).toMatchObject({ date: '2026-07-01', sampled: true, level: 0 })
    expect(calendar.weeks[0]?.days[1]?.title).toContain('未采样')
  })

  it('renders a fixed 365-day window with unsampled placeholders even when data is empty or stale', () => {
    const window = usageWindowEndingToday(365, new Date(2026, 10, 30))
    expect(window).toEqual({ start: '2025-12-01', end: '2026-11-30' })

    const empty = buildCalendar([], { window })
    const emptyDays = empty.weeks.flatMap(week => week.days).filter((day): day is NonNullable<typeof day> => day !== null)
    expect(emptyDays).toHaveLength(365)
    expect(empty.sampledDays).toBe(0)
    expect(empty.minDate).toBe('2025-12-01')
    expect(empty.maxDate).toBe('2026-11-30')
    expect(emptyDays.every(day => !day.sampled && day.level === -1)).toBe(true)
    expect(emptyDays.every(day => day.title.includes('未采样') || day.detail.includes('当天没有'))).toBe(true)

    const stale = buildCalendar(codexCalendarDays([{ date: '2025-01-01', inputTokens: 1, outputTokens: 1, totalTokens: 2 }]), { window })
    expect(stale.sampledDays).toBe(0)

    const sparse = buildCalendar(codexCalendarDays([{ date: '2026-11-30', inputTokens: 1, outputTokens: 1, totalTokens: 2 }]), { window })
    expect(sparse.sampledDays).toBe(1)
    expect(sparse.weeks.flatMap(week => week.days).filter(day => day?.sampled)).toHaveLength(1)
    expect(filterDailyWindow([{ date: '2025-11-30' }, { date: '2025-12-01' }, { date: '2026-11-30' }, { date: '2026-12-01' }], window).map(day => day.date)).toEqual(['2025-12-01', '2026-11-30'])
  })

  it('aggregates tokens by week and keeps the weekly label full-width', () => {
    const buckets = weeklyTokenBuckets([
      { date: '2026-06-29', inputTokens: 10, outputTokens: 5, totalTokens: 15 },
      { date: '2026-06-30', inputTokens: 100, outputTokens: 50, totalTokens: 150 },
    ])
    expect(buckets).toHaveLength(1)
    expect(buckets[0]).toMatchObject({ inputTokens: 110, outputTokens: 55, totalTokens: 165, label: '6月29日–7月5日' })
    expect(buckets[0]?.title).toContain('总计 165')
    const cumulative = cumulativeTokenPoints(buckets)
    expect(cumulative.total).toBe(165)
    expect(cumulative.points.at(-1)?.totalText).toBe('165')
  })

  it('adds money with exact decimals instead of floating point and never mixes currencies', () => {
    const daily = [
      { date: '2026-06-29', currency: 'CNY', decrease: '0.10' },
      { date: '2026-06-30', currency: 'CNY', decrease: '0.20' },
      { date: '2026-06-30', currency: 'USD', decrease: '0.25' },
    ]
    expect(formatDecimal(addDecimal(parseDecimal('0.10')!, parseDecimal('0.20')!))).toBe('0.30')
    expect(formatDecimal(parseDecimal('0.00')!)).toBe('0.00')
    const cny = weeklyMoneyBuckets('CNY', daily)
    expect(cny).toHaveLength(1)
    expect(cny[0]?.totalText).toBe('¥0.30')
    expect(cny[0]?.mapping).toBeCloseTo(0.3, 10)
    expect(weeklyMoneyBuckets('USD', daily)[0]?.totalText).toBe('$0.25')
    const cumulative = cumulativeMoneyPoints('CNY', cny)
    expect(cumulative.totalText).toBe('¥0.30')
    expect(cumulative.points.at(-1)?.totalText).toBe('¥0.30')
  })

  it('calendars money values per currency and preserves a sampled zero', () => {
    const days = deepseekCalendarDays('CNY', [
      { date: '2026-06-29', currency: 'CNY', decrease: '0.00' },
      { date: '2026-06-30', currency: 'CNY', decrease: '1.25' },
      { date: '2026-06-30', currency: 'USD', decrease: '2.00' },
    ])
    expect(days.map(day => day.value)).toEqual([0, 1.25])
    expect(days[0]?.title).toContain('¥0.00')
    expect(days[0]?.sampled).toBe(true)
  })

  it('uses the daily money maximum for the heatmap peak, not the weekly total', () => {
    const daily = [
      { date: '2026-06-29', currency: 'CNY', decrease: '5.00' },
      { date: '2026-06-30', currency: 'CNY', decrease: '3.00' },
      { date: '2026-06-30', currency: 'USD', decrease: '9.00' },
    ]
    expect(weeklyMoneyBuckets('CNY', daily)[0]?.totalText).toBe('¥8.00')
    expect(dailyDecreasePeak('CNY', daily)?.text).toBe('¥5.00')
    expect(dailyDecreasePeak('USD', daily)?.text).toBe('$9.00')
    expect(compareDecimal(parseDecimal('5.00')!, parseDecimal('3.00')!)).toBe(1)
    expect(compareDecimal(parseDecimal('0.10')!, parseDecimal('0.20')!)).toBe(-1)
  })

  it('keeps both years when the observed span crosses a year boundary', () => {
    expect(dateSpanText('2025-12-02', '2026-11-30')).toBe('2025年12月2日–2026年11月30日')
    expect(dateSpanText('2026-01-01', '2026-12-31')).toBe('2026年1月1日–12月31日')
    expect(dateSpanText('not-a-date', '2026-12-31')).toBe('')
  })
})

describe('usage appearance and window contracts', () => {
  it('normalizes appearance fonts and falls back on an unknown theme', () => {
    expect(normalizeUsageAppearance({ theme: 'neon', fonts: { scale: 500, titleSize: 0, bodySize: 99, metaSize: 10.6 } })).toEqual({
      theme: 'glass', fonts: { scale: 160, titleSize: 12, bodySize: 22, metaSize: 11 },
    })
    expect(normalizeUsageAppearance(null).fonts).toEqual({ scale: 100, titleSize: 16, bodySize: 13, metaSize: 11 })
  })

  it('exposes usage font sizes through the shared display style and keeps its own ranges', () => {
    const fonts = normalizeUsageFontSettings({ scale: 150, titleSize: 20, bodySize: 14, metaSize: 9 })
    expect(fonts).toEqual({ scale: 150, titleSize: 20, bodySize: 14, metaSize: 9 })
    expect(usageFontStyles(fonts)).toMatchObject({ '--usage-font-title': '30px', '--usage-font-body': '21px', '--usage-font-meta': '13.5px', '--usage-font-scale': '1.5' })
    expect(normalizeUsageFontSettings({ scale: 10, titleSize: 99, bodySize: 1, metaSize: 99 })).toEqual({ scale: 80, titleSize: 26, bodySize: 10, metaSize: 18 })
  })

  it('routes every custom titlebar action through the statistics window command', async () => {
    bridge.invoke.mockResolvedValue(undefined)
    const window = useUsageStatsWindow()
    await expect(window.perform('resize', 'northEast')).resolves.toBe(true)
    expect(bridge.invoke).toHaveBeenLastCalledWith('usage_stats_window_action', { action: 'resize', direction: 'northEast' })
    await expect(window.perform('close')).resolves.toBe(true)
    expect(bridge.invoke).toHaveBeenLastCalledWith('usage_stats_window_action', { action: 'close' })
    await expect(window.perform('drag')).resolves.toBe(true)
    expect(bridge.invoke).toHaveBeenLastCalledWith('usage_stats_window_action', { action: 'drag' })
    expect(window.actionError.value).toBe('')
  })

  it('reports a window-action failure without throwing', async () => {
    bridge.invoke.mockRejectedValueOnce('无窗口句柄')
    const window = useUsageStatsWindow()
    await expect(window.perform('minimize')).resolves.toBe(false)
    expect(window.actionError.value).toContain('窗口操作失败')
    expect(window.actionError.value).toContain('无窗口句柄')
  })

  it('does not call the native command in the web preview', async () => {
    bridge.desktop = false
    const window = useUsageStatsWindow()
    await expect(window.perform('close')).resolves.toBe(false)
    expect(bridge.invoke).not.toHaveBeenCalled()
  })
})

describe('usage statistics loading and entry', () => {
  it('exposes a loading state and then real data', async () => {
    let resolveRead!: (value: unknown) => void
    bridge.invoke.mockReturnValueOnce(new Promise(resolve => { resolveRead = resolve }))
    const state = useUsageStats()
    const loading = state.load()
    expect(state.loading.value).toBe(true)
    expect(state.initialLoading.value).toBe(true)
    expect(state.stats.value).toBeNull()

    resolveRead(payload)
    await loading
    expect(state.loading.value).toBe(false)
    expect(state.initialLoading.value).toBe(false)
    expect(state.stats.value?.codex.tokens?.totalTokens).toBe(4_600)
    expect(state.loadedAt.value).not.toBe('')
    expect(bridge.invoke).toHaveBeenCalledWith('usage_stats_read')
  })

  it('lets the in-flight read guard absorb a repeated refresh', async () => {
    let resolveRead!: (value: unknown) => void
    bridge.invoke.mockReturnValueOnce(new Promise(resolve => { resolveRead = resolve }))
    const state = useUsageStats()
    const first = state.load()
    await state.load()
    expect(bridge.invoke).toHaveBeenCalledTimes(1)
    resolveRead(payload)
    await first
    expect(state.stats.value?.codex.tokens?.totalTokens).toBe(4_600)
  })

  it('keeps the last successful payload when a refresh fails', async () => {
    bridge.invoke.mockResolvedValueOnce(payload)
    const state = useUsageStats()
    await state.load()
    bridge.invoke.mockRejectedValueOnce('统计服务暂时不可用')
    await state.load()
    expect(state.stats.value?.deepseek.balances).toHaveLength(2)
    expect(state.refreshError.value).toContain('刷新失败')
    expect(state.refreshError.value).toContain('上次成功读取的数据')
    expect(state.loading.value).toBe(false)
  })

  it('shows a first-load failure with no fabricated data', async () => {
    bridge.invoke.mockRejectedValueOnce('没有可读取的日志')
    const state = useUsageStats()
    await state.load()
    expect(state.stats.value).toBeNull()
    expect(state.refreshError.value).toContain('读取模型调用统计失败')
    expect(state.refreshError.value).toContain('没有可读取的日志')
  })

  it('opens the native statistics window with a parameterless invoke', async () => {
    bridge.invoke.mockResolvedValueOnce(undefined)
    const entry = useUsageStatsEntry()
    await expect(entry.open()).resolves.toBe(true)
    expect(bridge.invoke).toHaveBeenCalledTimes(1)
    expect(bridge.invoke).toHaveBeenCalledWith('usage_stats_open')
    expect(entry.entryError.value).toBe('')
  })

  it('reports an open failure visibly and clears it on a successful retry', async () => {
    bridge.invoke.mockRejectedValueOnce('窗口创建失败')
    const entry = useUsageStatsEntry()
    await expect(entry.open()).resolves.toBe(false)
    expect(entry.entryError.value).toContain('无法打开模型调用统计')
    expect(entry.entryError.value).toContain('窗口创建失败')

    bridge.invoke.mockResolvedValueOnce(undefined)
    await expect(entry.open()).resolves.toBe(true)
    expect(entry.entryError.value).toBe('')
  })

  it('explains that the statistics entry is desktop-only in the web preview', async () => {
    bridge.desktop = false
    const entry = useUsageStatsEntry()
    await expect(entry.open()).resolves.toBe(false)
    expect(bridge.invoke).not.toHaveBeenCalled()
    expect(entry.entryError.value).toContain('仅在桌面应用中可用')
  })

  it('ignores repeated clicks while the window is opening', async () => {
    let resolveOpen!: () => void
    bridge.invoke.mockReturnValueOnce(new Promise<void>(resolve => { resolveOpen = resolve }))
    const entry = useUsageStatsEntry()
    const first = entry.open()
    await expect(entry.open()).resolves.toBe(false)
    expect(bridge.invoke).toHaveBeenCalledTimes(1)
    resolveOpen()
    await expect(first).resolves.toBe(true)
  })
})

describe('usage statistics entry and standalone view wiring', () => {
  const read = (path: string) => readFileSync(new URL(`../src/${path}`, import.meta.url), 'utf8')

  it('places a visible keyboard-operable statistics entry in both quota panels', () => {
    for (const path of ['components/QuotaDetailPanel.vue', 'components/DockedQuotaPanel.vue']) {
      const source = read(path)
      expect(source).toMatch(/<button[^>]+aria-label="模型调用统计"[^>]+title="模型调用统计"[^>]+@click="openUsageStats"/)
      expect(source).toContain('role="alert"')
      expect(source).toContain('usage-entry-feedback')
    }
  })

  it('mounts the dedicated view for ?view=usage-stats without the desktop island', () => {
    const source = read('main.ts')
    expect(source).toContain("get('view') === 'usage-stats'")
    expect(source).toContain('createApp(UsageStatsView).mount')
    expect(source).toContain('usage-stats-mode')
  })

  it('keeps the refresh control focusable and announces refresh state politely', () => {
    const source = read('components/UsageStatsTitlebar.vue')
    expect(source).toContain(':aria-disabled="refreshing"')
    expect(source).not.toContain(':disabled="refreshing"')
    expect(source).toContain('role="status" aria-live="polite"')
    expect(source).toContain('正在刷新模型调用统计')
    expect(source).not.toContain('getCurrentWindow')
  })

  it('uses the custom titlebar, resize handles and daily/weekly/cumulative view switch', () => {
    const view = read('components/UsageStatsView.vue')
    const titlebar = read('components/UsageStatsTitlebar.vue')
    const windowCommand = read('composables/useUsageStatsWindow.ts')
    expect(view).toContain('<UsageStatsTitlebar')
    expect(view).toContain("id: 'daily', label: '每天'")
    expect(view).toContain("id: 'weekly', label: '每周'")
    expect(view).toContain("id: 'cumulative', label: '累计总量'")
    expect(view).toContain('<UsageCalendarHeatmap')
    expect(view).toContain('<UsageBarChart')
    expect(view).toContain('heat-color="var(--quota-five-hour)"')
    expect(view).toContain('heat-color="var(--color-deepseek)"')
    expect(titlebar).toContain('usage-resize-handle')
    expect(titlebar).toContain("perform('resize', direction)")
    expect(titlebar).toContain('usage-titlebar-status')
    expect(titlebar).not.toContain('最小化统计窗口')
    expect(titlebar).not.toContain('最大化或还原统计窗口')
    expect(windowCommand).toContain("invoke('usage_stats_window_action'")
  })

  it('uses a grey-to-blue heat scale with a readable minimum cell and horizontal reveal', () => {
    const source = read('components/UsageCalendarHeatmap.vue')
    const bar = read('components/UsageBarChart.vue')
    expect(source).toContain('--usage-heat-tone')
    expect(source).toContain('--usage-heat-cell: clamp(9px')
    expect(source).toContain('width: max-content')
    expect(source).toContain('overflow-x: auto')
    expect(source).toContain('revealHorizontal')
    expect(source).toContain('最近日期')
    expect(bar).toContain('data-bar-key')
    expect(bar).toContain('revealHorizontal')
    expect(bar).toContain('overflow-x: auto')
  })

  it('uses one fixed 365-day window for both calendars and lets the title size drive section headers', () => {
    const view = read('components/UsageStatsView.vue')
    const css = read('styles/usage-stats.css')
    const titlebar = read('components/UsageStatsTitlebar.vue')
    const preview = read('components/UsageFontPreview.vue')
    expect(view).toContain('const usageWindow = usageWindowEndingToday()')
    expect(view).toContain('filterDailyWindow(codex.value?.daily ?? [], usageWindow)')
    expect(view).toContain('filterDailyWindow(deepseek.value?.daily ?? [], usageWindow)')
    expect(view.match(/\{ window: usageWindow/g) ?? []).toHaveLength(2)
    expect(titlebar).toMatch(/\.usage-titlebar-heading \{[^}]*font-size: var\(--usage-font-title\)/)
    expect(titlebar).toContain('min-height: 60px')
    expect(css).toMatch(/\.usage-card-heading h2 \{ font-size: var\(--usage-font-title\)/)
    expect(css).toMatch(/\.usage-chart-heading h3 \{ font-size: var\(--usage-font-title\)/)
    expect(preview).toContain('font-size: var(--usage-font-title)')
  })

  it('refreshes the appearance contract on mount and focus', () => {
    const source = read('composables/useUsageStatsAppearance.ts')
    expect(source).toContain("invoke<unknown>('usage_stats_appearance')")
    expect(source).toContain("window.addEventListener('focus', onFocus)")
    expect(source).toContain("window.removeEventListener('focus', onFocus)")
    expect(source).toContain('onMounted')
  })

  it('keeps the contract-critical copy for local logs and observation-only decreases', () => {
    const source = read('components/UsageStatsView.vue')
    expect(source).toContain('当前可读取会话记录的累计')
    expect(source).toContain('兼容归档')
    expect(source).toContain('没有固定近期时间窗')
    expect(source).toContain('不是官方账单')
    expect(source).toContain('不能当作已结算账单')
    expect(source).toContain('尚无可见下降数据')
    expect(source).toContain('两次成功观测')
    expect(source).toContain('未采样日与可比较的 0 不同')
    expect(source).toContain('充值与首次样本不虚构消费')
    expect(source).toContain('跨日变化归到后一次采样日')
  })
})
