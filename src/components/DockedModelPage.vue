<script setup lang="ts">
import { computed } from 'vue'
import type { QuotaPage } from '../types/quota'
import { currencySymbol, findPeriod, moneyParts, percentText, quotaTone, resetText } from '../utils/quota'
import ProviderIcon from './ProviderIcon.vue'
import QuotaRing from './QuotaRing.vue'

const props = defineProps<{ page: QuotaPage }>()
const periods = computed(() => [...props.page.snapshot.periods].sort((a, b) => {
  const order = (key: string) => key === 'fiveHour' ? 0 : key === 'week' ? 1 : 2
  return order(a.key) - order(b.key)
}))
const week = computed(() => findPeriod(props.page.snapshot.periods, 'week'))
const fiveHour = computed(() => props.page.snapshot.periods.some((period) => period.key === 'fiveHour') ? findPeriod(props.page.snapshot.periods, 'fiveHour') : undefined)
const balance = computed(() => props.page.snapshot.balances[0])
const amount = computed(() => moneyParts(balance.value?.balance))
const hasBalance = computed(() => amount.value.whole !== '—')
const longAmount = computed(() => amount.value.whole.length > 8)
function formatBalance(value?: string) {
  const parts = moneyParts(value)
  return parts.whole === '—' ? '—' : `${currencySymbol(balance.value?.currency)}${parts.whole}${parts.fraction}`
}
</script>

<template>
  <article v-if="page.id === 'codex'" class="docked-model-page codex-page" aria-label="Codex 额度页" :data-provider="page.id">
    <h3 class="dock-model-title">{{ page.title }}</h3>
    <div class="dock-quota-visual">
      <QuotaRing :week="week" :five-hour="fiveHour" :status="page.snapshot.status"><template #center><ProviderIcon provider="codex" :size="34" x="43" y="43" /></template></QuotaRing>
    </div>
    <div class="dock-periods">
      <div v-for="period in periods" :key="period.key" class="dock-period" :class="[`period-${period.key}`, `quota-${quotaTone(period.remainingPercent)}`]">
        <div><span class="dock-period-label"><i />{{ period.key === 'week' ? '本周' : period.key === 'fiveHour' ? '5 小时' : period.label }}</span><strong>{{ percentText(period.remainingPercent) }}</strong></div>
        <p>{{ resetText(period.resetAt) }}</p>
      </div>
      <p v-if="periods.every(period => period.remainingPercent === null)" class="dock-data-note">等待获取额度数据</p>
    </div>
  </article>
  <article v-else class="docked-model-page deepseek-page" aria-label="DeepSeek 余额页" :data-provider="page.id">
    <div class="dock-money-heading"><h3 class="dock-model-title"><ProviderIcon provider="deepseek" :size="24" /><span>{{ page.title }}</span></h3><p>API 账户余额</p></div>
    <div class="dock-money-main"><span class="dock-money-caption">可用余额</span><div class="dock-money-amount" :class="{ 'is-depleted': page.snapshot.available === false, 'is-long': longAmount }"><span v-if="hasBalance" class="dock-money-currency">{{ currencySymbol(balance?.currency) }}</span>{{ amount.whole }}<span class="dock-money-fraction">{{ amount.fraction }}</span></div><span class="dock-money-available" :class="{ unavailable: page.snapshot.available === false, unknown: !hasBalance }"><i />{{ !hasBalance ? '等待获取' : page.snapshot.available === false ? '余额不足' : '余额可用' }}</span></div>
    <dl class="dock-money-breakdown"><div><dt>赠送余额</dt><dd>{{ hasBalance ? formatBalance(balance?.grantedBalance) : '—' }}</dd></div><div><dt>充值余额</dt><dd>{{ hasBalance ? formatBalance(balance?.toppedUpBalance) : '—' }}</dd></div></dl>
  </article>
</template>
