<script setup lang="ts">
import { computed, ref, watch, watchEffect } from 'vue'
import { useUsageStats } from '../composables/useUsageStats'
import { useUsageStatsAppearance } from '../composables/useUsageStatsAppearance'
import { usageFontStyles } from '../utils/display'
import { formatTokenCount, formatUsageTimestamp, hasTokenData, moneyText, periodUsageRows } from '../utils/usageStats'
import {
  buildCalendar, codexCalendarDays, cumulativeMoneyPoints, cumulativeTokenPoints, dailyDecreasePeak, dateSpanText, deepseekCalendarDays,
  filterDailyWindow, usageWindowEndingToday, weeklyMoneyBuckets, weeklyTokenBuckets, type ChartBar, type ChartLegend,
} from '../utils/usageCharts'
import AppIcon from './AppIcon.vue'
import ProviderIcon from './ProviderIcon.vue'
import UsageStatsTitlebar from './UsageStatsTitlebar.vue'
import UsageCalendarHeatmap from './UsageCalendarHeatmap.vue'
import UsageBarChart from './UsageBarChart.vue'
import UsageCumulativeChart from './UsageCumulativeChart.vue'

type UsageView = 'daily' | 'weekly' | 'cumulative'
const views: Array<{ id: UsageView; label: string }> = [{ id: 'daily', label: '每天' }, { id: 'weekly', label: '每周' }, { id: 'cumulative', label: '累计总量' }]
const granularity: Record<UsageView, string> = { daily: '每天 · 本机日', weekly: '每周 · 周一开始', cumulative: '每周累计 · 周一开始' }

const { stats, loading, refreshError, loadedAt, initialLoading, load } = useUsageStats()
const { appearance, appearanceError } = useUsageStatsAppearance()
const style = computed(() => usageFontStyles(appearance.value.fonts))
watchEffect(() => { if (typeof document !== 'undefined') document.documentElement.dataset.theme = appearance.value.theme })

const codex = computed(() => stats.value?.codex)
const tokens = computed(() => codex.value && hasTokenData(codex.value.tokens) ? codex.value.tokens : null)
const periods = computed(() => periodUsageRows(codex.value?.periods))
const deepseek = computed(() => stats.value?.deepseek)
const balances = computed(() => deepseek.value?.balances ?? [])
const changes = computed(() => deepseek.value?.changes ?? [])
const loadedLabel = computed(() => loadedAt.value ? `更新于 ${formatUsageTimestamp(loadedAt.value)}` : '尚未读取')

const codexView = ref<UsageView>('daily')
const deepseekView = ref<UsageView>('daily')
const usageWindow = usageWindowEndingToday()
const codexDaily = computed(() => filterDailyWindow(codex.value?.daily ?? [], usageWindow))
const codexDays = computed(() => codexCalendarDays(codexDaily.value))
const codexCalendar = computed(() => buildCalendar(codexDays.value, { window: usageWindow, unsampledDetail: '当天没有 Codex Token 记录' }))
const codexWeekly = computed(() => weeklyTokenBuckets(codexDaily.value))
const codexPeak = computed(() => codexDays.value.reduce((peak, day) => Math.max(peak, day.value), 0))
const codexPeakLabel = computed(() => codexCalendar.value.sampledDays ? formatTokenCount(codexPeak.value) : '—')
const codexSpanLabel = computed(() => dateSpanText(usageWindow.start, usageWindow.end))
const codexLegend: ChartLegend[] = [{ label: '输入 Token', color: 'var(--quota-five-hour)' }, { label: '输出 Token', color: 'var(--color-deepseek)' }]
const codexBars = computed<ChartBar[]>(() => codexWeekly.value.map(bucket => ({
  key: bucket.key, label: bucket.label, title: bucket.title, total: bucket.totalTokens,
  totalText: `总计 ${formatTokenCount(bucket.totalTokens)}（输入 ${formatTokenCount(bucket.inputTokens)} · 输出 ${formatTokenCount(bucket.outputTokens)}）`,
  segments: [
    { value: bucket.inputTokens, color: 'var(--quota-five-hour)', label: '输入 Token' },
    { value: bucket.outputTokens, color: 'var(--color-deepseek)', label: '输出 Token' },
  ],
})))
const codexCumulative = computed(() => cumulativeTokenPoints(codexWeekly.value))

const deepseekDaily = computed(() => filterDailyWindow(deepseek.value?.daily ?? [], usageWindow))
const currencies = computed(() => [...new Set([...balances.value.map(balance => balance.currency), ...deepseekDaily.value.map(day => day.currency)])])
const activeCurrency = ref('')
watch(currencies, list => { if (!list.includes(activeCurrency.value)) activeCurrency.value = list[0] ?? '' }, { immediate: true })
const selectedCurrency = computed(() => activeCurrency.value || currencies.value[0] || '')
const selectedBalance = computed(() => balances.value.find(balance => balance.currency === selectedCurrency.value))
const selectedChanges = computed(() => changes.value.filter(change => change.currency === selectedCurrency.value))
const deepseekDays = computed(() => deepseekCalendarDays(selectedCurrency.value, deepseekDaily.value))
const deepseekCalendar = computed(() => buildCalendar(deepseekDays.value, { window: usageWindow, unsampledDetail: '当天没有该币种的成功余额采样，不按 0 计算' }))
const deepseekWeekly = computed(() => weeklyMoneyBuckets(selectedCurrency.value, deepseekDaily.value))
const deepseekPeakLabel = computed(() => dailyDecreasePeak(selectedCurrency.value, deepseekDaily.value)?.text ?? '—')
const deepseekSpanLabel = computed(() => dateSpanText(usageWindow.start, usageWindow.end))
const deepseekLegend = computed<ChartLegend[]>(() => [{ label: `${selectedCurrency.value || '余额'} 下降估算`, color: 'var(--color-deepseek)' }])
const deepseekBars = computed<ChartBar[]>(() => deepseekWeekly.value.map(bucket => ({
  key: bucket.key, label: bucket.label, title: bucket.title, total: bucket.mapping, totalText: bucket.totalText,
  segments: [{ value: bucket.mapping, color: 'var(--color-deepseek)', label: `${selectedCurrency.value} 余额下降估算` }],
})))
const deepseekCumulative = computed(() => cumulativeMoneyPoints(selectedCurrency.value, deepseekWeekly.value))

void load()
</script>

<template>
  <div class="usage-stats-app" :data-theme="appearance.theme" :style="style">
    <UsageStatsTitlebar :refreshing="loading" :updated-label="loadedLabel" :appearance-error="appearanceError" @refresh="load" />
    <div class="usage-stats-scroll">
      <p v-if="refreshError" class="usage-stats-alert" role="alert">
        <AppIcon name="warning" :size="15" /><span>{{ refreshError }}</span>
      </p>

      <div v-if="initialLoading" class="usage-stats-state" role="status" aria-live="polite">
        <span class="usage-stats-loader" aria-hidden="true"><AppIcon name="refresh" :size="19" /></span>
        <h2>正在读取模型调用统计</h2>
        <p>正在汇总本机 Codex 日志与 DeepSeek 余额观测，请稍候。</p>
        <div class="usage-stats-skeleton" aria-hidden="true"><span /><span /><span /></div>
      </div>

      <div v-else-if="!stats" class="usage-stats-state">
        <span class="usage-stats-state-icon" aria-hidden="true"><AppIcon name="offline" :size="22" /></span>
        <h2>暂时无法读取统计</h2>
        <p>没有可显示的真实数据。请检查本机的 Codex 日志与 DeepSeek 配置后重新读取。</p>
        <button class="usage-stats-retry" type="button" @click="load"><AppIcon name="refresh" :size="14" />重新读取</button>
      </div>

      <main v-else class="usage-stats-content" aria-label="模型调用统计详情">
        <section class="usage-card" aria-labelledby="usage-codex-title">
          <header class="usage-card-header">
            <span class="usage-provider-box codex-box"><ProviderIcon provider="codex" :size="23" /></span>
            <div class="usage-card-heading"><h2 id="usage-codex-title">Codex</h2><p>Token 消耗与周期额度</p></div>
            <span class="usage-card-tag">本地日志</span>
          </header>

          <p v-if="codex?.error" class="usage-provider-error" role="alert">Codex 统计读取失败：{{ codex.error }}</p>

          <template v-if="tokens">
            <div class="usage-token-grid">
              <div class="usage-token"><span>输入 Token</span><strong>{{ formatTokenCount(tokens.inputTokens) }}</strong></div>
              <div class="usage-token"><span>输出 Token</span><strong>{{ formatTokenCount(tokens.outputTokens) }}</strong></div>
              <div class="usage-token usage-token-total"><span>总计</span><strong>{{ formatTokenCount(tokens.totalTokens) }}</strong></div>
            </div>
            <p class="usage-card-note"><AppIcon name="info" :size="13" /><span>总计为当前可读取会话记录的累计（兼容归档），没有固定近期时间窗，不是官方账单。下方图表按本机日期汇总近一年用量。</span></p>
          </template>

          <template v-else>
            <div v-if="periods.length" class="usage-period-list">
              <article v-for="period in periods" :key="period.key" class="usage-period" :class="[`tone-${period.tone}`, `period-${period.key}`]">
                <div class="usage-period-top"><span>{{ period.label }}</span><strong>{{ period.usedText }} 已用</strong></div>
                <div class="usage-period-track" role="progressbar" :aria-label="`${period.label}已用`" :aria-valuenow="period.usedPercent ?? undefined" aria-valuemin="0" aria-valuemax="100" :aria-valuetext="period.usedPercent === null ? '暂无数据' : undefined">
                  <span v-if="period.usedPercent !== null" :style="{ width: `${period.usedPercent}%` }" />
                </div>
                <p><AppIcon name="clock" :size="11" />{{ period.resetLabel }}</p>
                <p v-if="period.usedPercent === null" class="usage-period-unknown">剩余额度暂不可读，无法计算已用百分比。</p>
              </article>
            </div>
            <p v-else class="usage-card-empty">暂无 Token 与周期额度数据。</p>
            <p class="usage-card-note"><AppIcon name="info" :size="13" /><span>当前没有可读取的 Token 合计，周期用量由剩余百分比换算。</span></p>
          </template>

          <section class="usage-chart-block" aria-labelledby="usage-codex-chart-title">
            <div class="usage-chart-heading">
              <div><h3 id="usage-codex-chart-title">Token 活动</h3><p>{{ codexSpanLabel }} · {{ granularity[codexView] }}</p></div>
              <div class="usage-view-switch" role="tablist" aria-label="Codex 图表视图">
                <button v-for="view in views" :key="view.id" type="button" role="tab" :aria-selected="codexView === view.id" :class="{ selected: codexView === view.id }" @click="codexView = view.id">{{ view.label }}</button>
              </div>
            </div>
            <p v-if="codex?.coverageNote" class="usage-card-note" role="status"><AppIcon name="info" :size="13" /><span>{{ codex.coverageNote }}</span></p>
            <UsageCalendarHeatmap v-if="codexView === 'daily'" :model="codexCalendar" :max-label="codexPeakLabel" :span-label="codexSpanLabel" legend-label="Token 总量" heat-color="var(--quota-five-hour)" />
            <UsageBarChart v-else-if="codexView === 'weekly'" :items="codexBars" :legend="codexLegend" :granularity="granularity.weekly" empty-text="暂无可显示的周汇总。" />
            <UsageCumulativeChart v-else :points="codexCumulative.points" :total-text="codexCumulative.totalText" :granularity="granularity.cumulative" color="var(--quota-five-hour)" empty-text="暂无可显示的累计数据。" />
          </section>
        </section>

        <section class="usage-card" aria-labelledby="usage-deepseek-title">
          <header class="usage-card-header">
            <span class="usage-provider-box deepseek-box"><ProviderIcon provider="deepseek" :size="25" /></span>
            <div class="usage-card-heading"><h2 id="usage-deepseek-title">DeepSeek</h2><p>分币种余额与观测降幅</p></div>
            <span class="usage-card-tag">API 观测</span>
          </header>

          <p v-if="deepseek?.error" class="usage-provider-error" role="alert">DeepSeek 统计读取失败：{{ deepseek.error }}</p>

          <div v-if="balances.length" class="usage-balance-grid">
            <article v-for="(balance, index) in balances" :key="`${balance.currency}-${index}`" class="usage-balance" :class="{ selected: balance.currency === selectedCurrency }">
              <div class="usage-balance-top"><span>{{ balance.currency }}</span><span>可用余额</span></div>
              <strong class="usage-balance-value">{{ moneyText(balance.currency, balance.balance) }}</strong>
              <dl class="usage-balance-breakdown">
                <div><dt>赠送余额</dt><dd>{{ moneyText(balance.currency, balance.grantedBalance) }}</dd></div>
                <div><dt>充值余额</dt><dd>{{ moneyText(balance.currency, balance.toppedUpBalance) }}</dd></div>
              </dl>
            </article>
          </div>
          <p v-else class="usage-card-empty">暂无可用余额数据。</p>

          <section class="usage-chart-block" aria-labelledby="usage-deepseek-chart-title">
            <div class="usage-chart-heading">
              <div><h3 id="usage-deepseek-chart-title">余额降幅活动</h3><p>{{ deepseekSpanLabel }} · {{ granularity[deepseekView] }}</p></div>
              <div class="usage-view-switch" role="tablist" aria-label="DeepSeek 图表视图">
                <button v-for="view in views" :key="view.id" type="button" role="tab" :aria-selected="deepseekView === view.id" :class="{ selected: deepseekView === view.id }" @click="deepseekView = view.id">{{ view.label }}</button>
              </div>
            </div>
            <div v-if="currencies.length" class="usage-currency-switch" role="tablist" aria-label="余额币种">
              <button v-for="currency in currencies" :key="currency" type="button" role="tab" :aria-selected="selectedCurrency === currency" :class="{ selected: selectedCurrency === currency }" @click="activeCurrency = currency">{{ currency }}</button>
              <span v-if="selectedBalance" class="usage-currency-balance">{{ moneyText(selectedBalance.currency, selectedBalance.balance) }}</span>
            </div>
            <template v-if="selectedCurrency">
              <UsageCalendarHeatmap v-if="deepseekView === 'daily'" :model="deepseekCalendar" :max-label="deepseekPeakLabel" :span-label="deepseekSpanLabel" :legend-label="`${selectedCurrency} 余额下降`" heat-color="var(--color-deepseek)" />
              <UsageBarChart v-else-if="deepseekView === 'weekly'" :items="deepseekBars" :legend="deepseekLegend" :granularity="granularity.weekly" empty-text="暂无可显示的周汇总。" />
              <UsageCumulativeChart v-else :points="deepseekCumulative.points" :total-text="deepseekCumulative.totalText" :granularity="granularity.cumulative" color="var(--color-deepseek)" empty-text="暂无可显示的累计数据。" />
            </template>
            <p v-else class="usage-chart-empty">暂无可用币种，无法绘制余额降幅。</p>
            <p class="usage-card-note"><AppIcon name="info" :size="13" /><span>正额是按相邻成功采样推算的余额下降估算，跨日变化归到后一次采样日；未采样日与可比较的 0 不同，充值与首次样本不虚构消费，不是账单。金额周汇总使用精确十进制，图表高度与标签分开计算。</span></p>
          </section>

          <section class="usage-change-block" aria-labelledby="usage-change-title">
            <div class="usage-change-heading"><h3 id="usage-change-title">最近观测降幅</h3><span v-if="deepseek?.observedAt">最近观测 {{ formatUsageTimestamp(deepseek.observedAt) }}</span></div>
            <ul v-if="selectedChanges.length" class="usage-change-list">
              <li v-for="(change, index) in selectedChanges" :key="`${change.currency}-${change.from}-${change.to}-${index}`">
                <div class="usage-change-top"><strong>{{ moneyText(change.currency, change.decrease) }}</strong><span>{{ change.currency }}</span></div>
                <p>两次成功观测：{{ formatUsageTimestamp(change.from) }} → {{ formatUsageTimestamp(change.to) }}</p>
              </li>
            </ul>
            <p v-else class="usage-change-empty">尚无可见下降数据。至少需要两次成功观测，才会显示可比较的余额降幅。</p>
            <p class="usage-card-note"><AppIcon name="info" :size="13" /><span>降幅来自两次成功观测之间的余额变化，不能当作已结算账单。</span></p>
          </section>
        </section>
      </main>

      <footer class="usage-stats-footer">
        <span>数据仅在本机读取 · 本机日 · 周从周一开始</span>
        <span>AGENT ISLAND · USAGE</span>
      </footer>
    </div>
  </div>
</template>
