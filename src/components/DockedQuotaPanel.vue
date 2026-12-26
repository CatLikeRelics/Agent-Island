<script setup lang="ts">
import { computed } from 'vue'
import { usePreviewStore } from '../stores/preview'
import type { DockEdge } from '../types/quota'
import AppIcon from './AppIcon.vue'
import DockedModelPage from './DockedModelPage.vue'
import QuotaPagination from './QuotaPagination.vue'
import MailPage from './MailPage.vue'
import MemoIslandPage from './MemoIslandPage.vue'
import MijiaPowerPage from './MijiaPowerPage.vue'
import { useMailStore } from '../stores/mail'
import { useMijiaPowerStore } from '../stores/mijiaPower'
import { isDesktop } from '../desktop/bridge'
import { useUsageStatsEntry } from '../composables/useUsageStatsEntry'

const props = defineProps<{ edge: Exclude<DockEdge, 'none'> }>()
defineEmits<{ dragstart: [event: PointerEvent]; close: [] }>()
const store = usePreviewStore()
const mail = useMailStore()
const { opening: usageOpening, entryError: usageEntryError, open: openUsageStats } = useUsageStatsEntry()
const isMail = computed(() => store.activePage?.kind === 'mail')
const isMemo = computed(() => store.activePage?.kind === 'memo')
const isPower = computed(() => store.activePage?.kind === 'power')
const power = useMijiaPowerStore()
const refreshing = computed(() => isPower.value ? power.loading : isMail.value ? mail.refreshing : store.isRefreshing)
const refreshLabel = computed(() => isPower.value ? '刷新插座功率' : isMail.value ? '刷新邮件' : '刷新额度')
function refresh() {
  if (isPower.value) return power.refresh()
  return isMail.value ? mail.refresh() : store.refresh()
}
const horizontal = computed(() => props.edge === 'top')
const status = computed(() => {
  if (isPower.value) return { tone: 'refreshing', text: '局域网功率' }
  if (isMail.value) return { tone: mail.refreshing ? 'refreshing' : mail.syncError ? 'error' : 'normal', text: mail.refreshing ? '正在刷新' : isDesktop ? mail.syncError ? '同步异常' : mail.accounts.length ? '最近邮件' : '未配置邮箱' : '演示邮箱' }
  const snapshot = store.activePage?.kind === 'quota' ? store.activePage.snapshot : undefined
  if (snapshot?.status === 'refreshing') return { tone: 'refreshing', text: '正在刷新' }
  if (snapshot?.status === 'error') return { tone: 'error', text: '连接异常' }
  if (snapshot?.status === 'stale') return { tone: 'stale', text: '数据待更新' }
  if (snapshot?.providerId === 'codex' && store.scenario === 'low') return { tone: 'low', text: '额度偏低' }
  if (snapshot?.providerId === 'deepseek' && snapshot.available === false) return { tone: 'depleted', text: '余额不足' }
  if (store.shape === 'missing') return { tone: 'stale', text: '等待获取' }
  return { tone: 'normal', text: '状态正常' }
})
const notice = computed(() => store.activePage?.kind === 'quota' ? store.activePage.snapshot.error ?? (store.activePage.snapshot.status === 'stale' ? '历史快照 · 12 分钟前更新' : '') : '')
function handleArrowKey(event: KeyboardEvent) {
  if ((event.target as Element).closest('button, input, select') || (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight')) return
  event.preventDefault()
  store.stepPage(event.key === 'ArrowLeft' ? -1 : 1)
}
</script>

<template>
  <section class="docked-quota-panel product-surface" :class="[`dock-${edge}`, horizontal ? 'layout-horizontal' : 'layout-vertical', { 'has-single-page': store.pages.length <= 1, 'has-notice': notice, 'is-mail-page': isMail, 'is-memo-page': isMemo }]" :aria-label="isMemo ? '吸附备忘录' : isMail ? '吸附邮箱概览' : '吸附额度概览'" tabindex="-1" @keydown="handleArrowKey">
    <div class="dock-panel-layout">
    <header class="dock-overview-header" data-drag-handle @pointerdown="$emit('dragstart', $event)">
      <div class="dock-overview-heading"><h2>{{ isMemo ? '备忘录' : isPower ? '插座功率' : isMail ? '邮箱' : '额度概览' }}</h2><span v-if="!isPower && !isMemo" class="status-indicator" :class="status.tone" :title="status.text" role="status"><i /><span class="dock-status-text">{{ status.text }}</span></span></div>
      <div class="dock-overview-actions"><button class="icon-button usage-entry-button" :disabled="usageOpening" :aria-busy="usageOpening" aria-label="模型调用统计" title="模型调用统计" @click="openUsageStats"><AppIcon name="chart" :size="12" /></button><button class="icon-button" :class="{ active: store.pinned }" :aria-label="store.pinned ? '取消固定详情' : '固定详情'" :aria-pressed="store.pinned" title="固定展开面板" @click="store.pinned = !store.pinned"><AppIcon name="pin" :size="12" /></button><button v-if="!isMemo" class="icon-button" :class="{ spinning: refreshing }" :disabled="refreshing || (isPower && power.diagnosing)" :aria-label="refreshLabel" :title="refreshLabel" @click="refresh"><AppIcon name="refresh" :size="14" /></button><button class="icon-button" aria-label="打开设置" title="设置" @click="store.openSettings"><AppIcon name="settings" :size="14" /></button><button class="icon-button dock-close" aria-label="收起详情" title="收起" @click="$emit('close')"><AppIcon name="close" :size="13" /></button></div>
    </header>
    <p v-if="usageEntryError" class="usage-entry-feedback" role="alert">{{ usageEntryError }}</p>
    <p v-if="notice" class="dock-notice" :class="status.tone" role="status">{{ notice }}</p>
    <div class="dock-page-viewport" aria-live="polite">
      <Transition name="quota-page" mode="out-in"><MailPage v-if="isMail" key="mail" :horizontal="horizontal" :fit-available="!horizontal" /><MijiaPowerPage v-else-if="isPower" key="power" /><MemoIslandPage v-else-if="isMemo" key="memo" :horizontal="horizontal" /><DockedModelPage v-else-if="store.activePage?.kind === 'quota'" :key="store.activePage.id" :page="store.activePage" /><p v-else class="dock-empty-page">暂无额度数据</p></Transition>
    </div>
    <QuotaPagination :pages="store.pages" :active-id="store.activePageId" :horizontal="horizontal" @previous="store.stepPage(-1)" @next="store.stepPage(1)" @select="store.selectPage" />
    </div>
  </section>
</template>
