<script setup lang="ts">
import { computed } from 'vue'
import { usePreviewStore } from '../stores/preview'
import { currencySymbol, findPeriod, moneyParts } from '../utils/quota'
import ProviderIcon from './ProviderIcon.vue'
import QuotaRing from './QuotaRing.vue'
import MailBell from './MailBell.vue'
import { useMailStore } from '../stores/mail'

const store = usePreviewStore()
const mail = useMailStore()
defineProps<{ dragging: boolean }>()
const emit = defineEmits<{ pointerdown: [event: PointerEvent]; activate: [] }>()
const week = computed(() => findPeriod(store.codex.periods, 'week'))
const fiveHour = computed(() => store.codex.periods.some((period) => period.key === 'fiveHour') ? findPeriod(store.codex.periods, 'fiveHour') : undefined)
const money = computed(() => moneyParts(store.deepseek.balances[0]?.balance))
const sideDocked = computed(() => store.dockEdge === 'left' || store.dockEdge === 'right')
function preferMailbox() {
  if (store.settings.detailTrigger !== 'hover' || store.settingsOpen) return
  store.selectPage('mail'); store.activeTab = 'mail'
}
</script>

<template>
  <button type="button" class="floating-pill product-surface" :class="[`dock-${store.dockEdge}`, { 'is-dragging': dragging, 'pill-depleted': store.scenario === 'depleted' || store.deepseek.available === false, 'pill-long': store.longBalance, 'has-mail': mail.hasUnread }]"
    :aria-expanded="store.detailOpen" aria-controls="quota-detail" aria-label="打开或收起额度详情；可拖动胶囊" @pointerdown="emit('pointerdown', $event)" @click="event => { if (event.detail === 0) emit('activate') }" @keydown.space.prevent="emit('activate')">
    <span class="pill-codex" title="Codex 额度">
      <ProviderIcon v-if="!sideDocked" provider="codex" :size="23" />
      <QuotaRing :week="week" :five-hour="fiveHour" compact :status="store.codex.status" />
    </span>
    <span class="pill-divider" />
    <span class="pill-deepseek" title="DeepSeek API 余额">
      <ProviderIcon v-if="!sideDocked" provider="deepseek" :size="25" />
      <span class="pill-money"><span v-if="money.whole !== '—'" class="pill-currency">{{ currencySymbol(store.deepseek.balances[0]?.currency) }}</span>{{ money.whole }}<span class="pill-fraction">{{ money.fraction }}</span></span>
    </span>
    <span v-if="mail.hasUnread" class="pill-mail-notification" data-mail-trigger :title="`查看邮箱 · ${mail.unreadCount} 封未读邮件`" @pointerenter="preferMailbox" @pointerdown.stop @click.stop="store.openMailbox"><MailBell /></span>
    <span v-if="store.scenario === 'error' || store.scenario === 'stale'" class="pill-status-dot" :class="store.scenario" />
  </button>
</template>
