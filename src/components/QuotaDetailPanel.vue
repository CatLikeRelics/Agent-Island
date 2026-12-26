<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { usePreviewStore } from '../stores/preview'
import { useMijiaPowerStore } from '../stores/mijiaPower'
import { currencySymbol, findPeriod, moneyParts, percentText, quotaTone, resetText } from '../utils/quota'
import AppIcon from './AppIcon.vue'
import ProviderIcon from './ProviderIcon.vue'
import QuotaRing from './QuotaRing.vue'
import SettingsPanel from './SettingsPanel.vue'
import MailPage from './MailPage.vue'
import MemoIslandPage from './MemoIslandPage.vue'
import MijiaPowerPage from './MijiaPowerPage.vue'
import { isDesktop, mijiaPlug } from '../desktop/bridge'
import { useUsageStatsEntry } from '../composables/useUsageStatsEntry'
import PeripheralWindowButton from './PeripheralWindowButton.vue'

const store = usePreviewStore()
const { opening: usageOpening, entryError: usageEntryError, open: openUsageStats } = useUsageStatsEntry()
const panel = ref<HTMLElement>()
const power = useMijiaPowerStore()
const isMemo = computed(() => store.activeTab === 'memo')
const isPower = computed(() => store.activeTab === 'power')
const mailHeight = ref<number>()
watch(() => store.activeTab, tab => {
  // Read the previous tab before Vue replaces its content. Hidden/direct opens
  // fall back to the retained quota layout, so no arbitrary height is needed.
  const height = panel.value?.offsetHeight ? parseFloat(getComputedStyle(panel.value).height) : 0
  mailHeight.value = (tab === 'mail' || tab === 'memo') && height > 0 ? height : undefined
})
const week = computed(() => findPeriod(store.codex.periods, 'week'))
const fiveHour = computed(() => store.codex.periods.some((period) => period.key === 'fiveHour') ? findPeriod(store.codex.periods, 'fiveHour') : undefined)
const money = computed(() => moneyParts(store.deepseek.balances[0]?.balance))
const balance = computed(() => store.deepseek.balances[0]!)
function formattedBalance(value?: string) {
  const parts = moneyParts(value)
  return parts.whole === '—' ? '—' : `${currencySymbol(balance.value.currency)}${parts.whole}${parts.fraction}`
}
const statusLabel = computed(() => {
  if (isDesktop && !store.isRefreshing && [store.codex, store.deepseek].some(snapshot => snapshot.status === 'error')) return [store.codex, store.deepseek].some(snapshot => snapshot.status === 'ready') ? '部分连接' : '等待连接'
  return ({ normal: '状态正常', low: '额度偏低', depleted: '余额不足', refreshing: '正在刷新', stale: '数据待更新', error: '连接异常' })[store.isRefreshing ? 'refreshing' : store.scenario]
})
const banner = computed(() => store.scenario === 'error' ? '连接暂时中断，正在显示上次成功获取的数据。' : store.scenario === 'stale' ? '当前为历史快照，刷新后查看最新额度。' : store.scenario === 'low' ? '额度即将用尽，留意下次重置时间。' : store.scenario === 'depleted' ? 'DeepSeek 余额不足，充值后即可继续使用。' : '')
</script>

<template>
  <section id="quota-detail" ref="panel" class="detail-panel product-surface" :class="{ 'settings-active': store.activeTab === 'settings' }" :style="{ height: mailHeight ? mailHeight + 'px' : undefined }" :aria-label="isMemo ? '备忘录详情' : store.activeTab === 'mail' ? '邮箱详情' : '额度详情'">
    <header class="detail-header">
      <div class="detail-heading"><span class="detail-brand-mark"><AppIcon :name="isMemo ? 'note' : isPower ? 'plug' : store.activeTab === 'mail' ? 'mail' : 'sparkles'" :size="15" /></span><h2>{{ isMemo ? '备忘录' : isPower ? '插座功率' : store.activeTab === 'quota' ? '额度概览' : store.activeTab === 'mail' ? '邮箱' : '偏好设置' }}</h2></div>
      <div class="detail-actions">
        <button class="icon-button usage-entry-button" :disabled="usageOpening" :aria-busy="usageOpening" aria-label="模型调用统计" title="模型调用统计" @click="openUsageStats"><AppIcon name="chart" :size="15" /></button>
        <PeripheralWindowButton />
        <button class="icon-button" :class="{ active: store.pinned }" :aria-label="store.pinned ? '取消固定详情' : '固定详情'" :aria-pressed="store.pinned" :title="store.pinned ? '取消固定' : '固定详情'" @click="store.pinned = !store.pinned"><AppIcon name="pin" :size="15" /></button>
        <button v-if="isPower" class="icon-button" :class="{ spinning: power.loading }" :disabled="power.loading || power.diagnosing" aria-label="刷新插座功率" title="刷新插座功率" @click="power.refresh"><AppIcon name="refresh" :size="15" /></button>
        <button v-else-if="!isMemo" class="icon-button" :class="{ spinning: store.isRefreshing }" :disabled="store.isRefreshing" aria-label="刷新额度" :title="isDesktop ? '刷新额度' : '刷新演示数据'" @click="store.refresh"><AppIcon name="refresh" :size="15" /></button>
        <span class="action-divider" />
        <button class="icon-button" :aria-label="store.settingsOpen ? '返回额度' : '关闭详情'" :title="store.settingsOpen ? '返回额度概览' : '收起详情'" @click="store.settingsOpen ? store.closeSettings() : store.detailOpen = false"><AppIcon :name="store.settingsOpen ? 'chevron' : 'close'" :size="16" /></button>
      </div>
    </header>

    <p v-if="usageEntryError" class="usage-entry-feedback" role="alert">{{ usageEntryError }}</p>

    <div class="detail-scroll" :class="{ 'mail-active': store.activeTab === 'mail' }">
      <!-- Keep the quota layout as the size reference when the mailbox overlays it. -->
      <div v-if="store.activeTab === 'quota' || store.activeTab === 'mail'" class="quota-overview" :class="{ 'mail-size-reference': store.activeTab === 'mail' }" :aria-hidden="store.activeTab === 'mail' ? true : undefined" :inert="store.activeTab === 'mail'">
        <div class="overview-status"><span class="status-indicator" :class="store.isRefreshing ? 'refreshing' : store.scenario"><i />{{ statusLabel }}</span><span>{{ store.updateLabel }}</span></div>
        <div v-if="banner" class="status-banner" :class="store.scenario" role="status"><AppIcon :name="store.scenario === 'error' ? 'offline' : store.scenario === 'stale' ? 'clock' : 'warning'" :size="15" /><span>{{ banner }}</span></div>
        <section class="provider-section codex-section" aria-label="Codex 额度">
          <div class="provider-heading"><span class="provider-logo-box codex-logo-box"><ProviderIcon provider="codex" :size="25" /></span><div><h3>Codex <span v-if="!isDesktop || store.codex.accountLabel?.includes(' · ')" class="plan-tag">{{ isDesktop ? store.codex.accountLabel?.split(' · ')[1] : 'Plus' }}</span></h3><p>订阅额度</p></div><span class="provider-meta">周期用量</span></div>
          <p v-if="isDesktop && store.codex.error" class="native-provider-error">{{ store.codex.error }}</p>
          <div class="codex-quota-body">
            <QuotaRing :week="week" :five-hour="fiveHour" :status="store.codex.status" />
            <div class="quota-legends">
              <div v-for="period in store.codex.periods" :key="period.key" class="quota-legend" :class="[`legend-${period.key}`, `tone-${quotaTone(period.remainingPercent)}`]">
                <div class="legend-top"><span><i />{{ period.label }}</span><strong>{{ percentText(period.remainingPercent) }}</strong></div>
                <div class="quota-progress" role="progressbar" :aria-label="`${period.label}剩余`" :aria-valuenow="period.remainingPercent ?? undefined" :aria-valuemin="0" :aria-valuemax="100"><span :style="{ width: `${findPeriod(store.codex.periods, period.key) ?? 0}%` }" /></div>
                <p><AppIcon name="clock" :size="10" />{{ resetText(period.resetAt) }}</p>
              </div>
              <p v-if="store.shape === 'missing'" class="missing-note">等待获取额度数据</p>
            </div>
          </div>
          <div class="quota-note"><span class="tiny-dot" />{{ store.shape === 'single' ? '当前仅提供周额度' : '圆环与百分比均表示剩余额度' }}</div>
        </section>

        <div class="provider-separator" />

        <section class="provider-section deepseek-section" aria-label="DeepSeek 余额">
          <p v-if="isDesktop && store.deepseek.error" class="native-provider-error">{{ store.deepseek.error }}</p>
          <div class="provider-heading"><span class="provider-logo-box deepseek-logo-box"><ProviderIcon provider="deepseek" :size="27" /></span><div><h3>DeepSeek</h3><p>API 账户余额</p></div><span class="currency-tag">{{ balance.currency }}</span></div>
          <div class="balance-main"><div><span class="balance-label">可用余额</span><div class="balance-amount" :class="{ 'balance-empty': store.scenario === 'depleted', 'balance-long': store.longBalance }"><span v-if="money.whole !== '—'" class="balance-currency">{{ currencySymbol(balance.currency) }}</span>{{ money.whole }}<span class="balance-fraction">{{ money.fraction }}</span></div></div><span class="balance-availability" :class="{ unavailable: store.deepseek.available === false }"><span />{{ store.shape === 'missing' || money.whole === '—' ? '待获取' : store.deepseek.available ? '可用' : '不足' }}</span></div>
          <div class="balance-breakdown"><div><span>赠送余额</span><strong>{{ store.shape === 'missing' ? '—' : formattedBalance(balance.grantedBalance) }}</strong></div><span class="breakdown-divider" /><div><span>充值余额</span><strong>{{ store.shape === 'missing' ? '—' : formattedBalance(balance.toppedUpBalance) }}</strong></div></div>
        </section>
      </div>
      <div v-if="store.activeTab === 'mail'" class="floating-mail-content"><p class="floating-mail-caption"><span>{{ isDesktop ? '全部邮件' : '演示邮件' }}</span><button @click="store.openSettings">管理邮箱账号<AppIcon name="chevron" :size="11" /></button></p><MailPage horizontal show-all /></div>
      <MemoIslandPage v-else-if="isMemo && store.settings.memoEnabled" floating />
      <SettingsPanel v-else-if="store.activeTab === 'settings'" />
      <MijiaPowerPage v-else-if="isPower && store.detailOpen && mijiaPlug.enabled" />
    </div>

    <footer class="detail-footer"><nav aria-label="详情导航"><button :class="{ selected: store.activeTab === 'quota' }" :aria-pressed="store.activeTab === 'quota'" @click="store.closeSettings()"><AppIcon name="chart" :size="15" />额度</button><button :class="{ selected: store.activeTab === 'mail' }" :aria-pressed="store.activeTab === 'mail'" @click="store.openMailbox"><AppIcon name="mail" :size="15" />邮箱</button><button v-if="mijiaPlug.enabled" :class="{ selected: isPower }" :aria-pressed="isPower" @click="store.closeSettings(); store.activeTab = 'power'"><AppIcon name="plug" :size="15" />插座</button><button v-if="store.settings.memoEnabled" :class="{ selected: isMemo }" :aria-pressed="isMemo" @click="store.closeSettings(); store.activeTab = 'memo'"><AppIcon name="note" :size="15" />备忘录</button><button :class="{ selected: store.activeTab === 'settings' }" :aria-pressed="store.activeTab === 'settings'" @click="store.openSettings"><AppIcon name="settings" :size="15" />设置</button></nav><span class="detail-footer-brand">AGENT ISLAND <i /></span></footer>
  </section>
</template>
