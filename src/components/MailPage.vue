<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, onUpdated, ref, watch } from 'vue'
import { useMailStore } from '../stores/mail'
import { mailTime, remainingTime } from '../utils/mail'
import AppIcon from './AppIcon.vue'

const props = defineProps<{ horizontal?: boolean; fitAvailable?: boolean; showAll?: boolean }>()
const mail = useMailStore()
const copiedId = ref('')
const copyError = ref('')
const list = ref<HTMLElement>(), capacity = ref(5)
const visibleMessages = computed(() => props.showAll ? mail.sortedMessages : mail.sortedMessages.slice(0, props.fitAvailable ? capacity.value : 3))
let observer: ResizeObserver | undefined, rowHeight = 0
let observedRows: HTMLElement[] = []
function measureCapacity() {
  if (!props.fitAvailable || !list.value) return
  const rows = [...list.value.querySelectorAll<HTMLElement>('.mail-summary')]
  // The first row has no separator; subsequent rows add a 1px top border.
  const height = rows[0]?.getBoundingClientRect().height ?? 0
  if (height > 0) rowHeight = height + 1
  if (rowHeight > 0 && list.value.clientHeight > 0) capacity.value = Math.max(0, Math.floor((list.value.clientHeight + 1) / rowHeight))
  const nextRows = rows.slice(0, 2)
  observedRows.filter(row => !nextRows.includes(row)).forEach(row => observer?.unobserve(row))
  nextRows.filter(row => !observedRows.includes(row)).forEach(row => observer?.observe(row))
  observedRows = nextRows
}
onMounted(() => { observer = new ResizeObserver(measureCapacity); if (list.value) observer.observe(list.value); measureCapacity() })
onUpdated(measureCapacity)
watch(() => [props.fitAvailable, mail.sortedMessages.length, Boolean(mail.activeCode)], async () => { if (props.fitAvailable) capacity.value = 5; await nextTick(); measureCapacity() })
let copyTimer: ReturnType<typeof setTimeout> | undefined
async function copyCode() {
  const code = mail.activeCode
  if (!code) return
  copyError.value = ''
  try {
    await navigator.clipboard.writeText(code.value)
    copiedId.value = code.messageId
    clearTimeout(copyTimer)
    copyTimer = setTimeout(() => { copiedId.value = '' }, 1800)
  } catch { copyError.value = '复制失败，可手动选择验证码' }
}
onBeforeUnmount(() => { clearTimeout(copyTimer); observer?.disconnect() })
</script>

<template>
  <article class="mail-page" :class="{ 'mail-horizontal': horizontal, 'mail-with-code': mail.activeCode, 'fit-list': fitAvailable }" aria-label="邮箱页" data-provider="mail">
    <section v-if="mail.activeCode" class="verification-card" aria-label="有效验证码">
      <div class="verification-heading"><span>验证码</span><button v-if="mail.codes.length > 1" class="verification-switch" aria-label="切换验证码" title="切换其他有效验证码" @click="mail.nextCode"><AppIcon name="refresh" :size="10" />切换</button></div>
      <button class="verification-copy" :aria-label="`复制验证码 ${mail.activeCode.value}`" @click="copyCode">
        <strong class="verification-value" :class="{ 'verification-value-long': mail.activeCode.value.length > 10 }">{{ mail.activeCode.value }}</strong>
        <span class="verification-account" :title="mail.accountName(mail.activeCode.accountId)">{{ mail.accountName(mail.activeCode.accountId) }}</span>
        <span class="verification-countdown" :class="{ urgent: mail.activeCode.expiresAt - mail.now < 30_000 }">剩余 <time>{{ remainingTime(mail.activeCode.expiresAt, mail.now) }}</time></span>
        <span class="verification-copy-hint" role="status"><AppIcon :name="copiedId === mail.activeCode.messageId ? 'check' : 'copy'" :size="10" />{{ copiedId === mail.activeCode.messageId ? '已复制' : '点击复制' }}</span>
      </button>
      <p v-if="copyError" class="mail-copy-error" role="status">{{ copyError }}</p>
    </section>
    <div ref="list" class="mail-recent-list" :aria-label="showAll ? '邮件列表' : '最近邮件'">
      <button v-for="message in visibleMessages" :key="message.id" class="mail-summary" :class="{ unread: !message.read }" :aria-label="`阅读邮件：${message.subject}`" @click="mail.openReader(message.id)">
        <span class="mail-unread-dot" aria-hidden="true" />
        <span class="mail-summary-heading"><strong>{{ message.sender }}</strong><time>{{ mailTime(message.receivedAt, mail.now) }}</time></span>
        <span class="mail-summary-subject" :title="message.subject">{{ message.subject }}</span>
        <span v-if="!mail.activeCode" class="mail-summary-account">{{ mail.accountName(message.accountId) }}</span>
      </button>
      <div v-if="!mail.sortedMessages.length" class="mail-page-empty"><AppIcon name="mail" :size="26" /><strong>{{ mail.refreshing ? '正在同步邮件' : mail.syncError ? '邮件同步失败' : '暂无邮件' }}</strong><span>{{ mail.syncError || '新邮件会显示在这里' }}</span><button @click="mail.openAccounts">配置邮箱账号</button></div>
    </div>
  </article>
</template>
