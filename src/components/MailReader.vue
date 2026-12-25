<script setup lang="ts">
import { ref, watch } from 'vue'
import { useMailStore } from '../stores/mail'
import { mailDate, mailTime } from '../utils/mail'
import AppIcon from './AppIcon.vue'
import MailOverlay from './MailOverlay.vue'
import MailBody from './MailBody.vue'
import type { MailReadFilter } from '../types/mail'

const mail = useMailStore()
const mobileView = ref<'list' | 'message'>('message')
watch(() => mail.readerOpen, open => { if (open) mobileView.value = mail.selectedMessage ? 'message' : 'list' })
function selectMessage(id: string) { mail.selectMessage(id); mobileView.value = 'message' }
const filters: Array<{ id: MailReadFilter; title: string }> = [{ id: 'all', title: '全部' }, { id: 'unread', title: '未读' }, { id: 'read', title: '已读' }]
</script>

<template>
  <MailOverlay :open="mail.readerOpen" label="邮件阅读" variant="mail-reader" @close="mail.readerOpen = false">
    <header class="mail-dialog-header"><div><AppIcon name="mail" :size="17" /><h2>邮箱</h2><span class="mail-demo-label">{{ mail.sourceLabel }}</span></div><div class="mail-dialog-actions"><button class="icon-button" :class="{ spinning: mail.refreshing }" :disabled="mail.refreshing" aria-label="刷新邮件" title="刷新邮件" @click="mail.refresh"><AppIcon name="refresh" :size="16" /></button><button class="icon-button" aria-label="关闭邮件阅读" @click="mail.readerOpen = false"><AppIcon name="close" :size="18" /></button></div></header>
    <div class="mail-reader-body" :class="`show-${mobileView}`">
      <aside class="mail-reader-sidebar" aria-label="邮件列表与筛选">
        <div class="mail-filter-controls"><label class="mail-account-filter"><span class="sr-mail-label">筛选邮箱账号</span><select v-model="mail.accountFilter" aria-label="筛选邮箱账号"><option value="all">全部邮箱</option><option v-for="account in mail.accounts" :key="account.id" :value="account.id">{{ account.name }}</option></select><AppIcon name="down" :size="14" /></label><div class="mail-read-filters" role="group" aria-label="筛选已读状态"><button v-for="filter in filters" :key="filter.id" :class="{ selected: mail.readFilter === filter.id }" :aria-pressed="mail.readFilter === filter.id" @click="mail.readFilter = filter.id">{{ filter.title }}</button></div></div>
        <div class="mail-unread-actions"><span>{{ mail.filteredUnreadCount }} 封未读</span><button :disabled="mail.markingAllRead || !mail.filteredUnreadCount" title="将当前筛选邮箱的收件箱全部标为已读" @click="mail.markAllRead"><AppIcon name="check" :size="13" />{{ mail.markingAllRead ? '正在清除…' : '清除未读' }}</button></div>
        <p v-if="mail.readAllFeedback" class="mail-read-feedback" role="status">{{ mail.readAllFeedback }}</p>
        <div class="mail-reader-list"><button v-for="message in mail.filteredMessages" :key="message.id" class="mail-list-item" :class="{ selected: message.id === mail.selectedMessageId, unread: !message.read }" :aria-current="message.id === mail.selectedMessageId ? 'true' : undefined" :aria-label="`${message.read ? '已读' : '未读'}：${message.subject}`" @click="selectMessage(message.id)"><span class="mail-unread-dot" aria-hidden="true" /><span class="mail-list-item-head"><strong>{{ message.sender }}</strong><time>{{ mailTime(message.receivedAt, mail.now) }}</time></span><span class="mail-list-item-subject">{{ message.subject }}</span><span class="mail-account-badge">{{ mail.accountName(message.accountId) }}</span></button><div v-if="!mail.filteredMessages.length" class="mail-list-empty"><AppIcon name="mail" :size="24" /><p>没有符合筛选的邮件</p></div></div>
      </aside>
      <section class="mail-reader-content" aria-label="邮件正文">
        <button class="mail-mobile-back" @click="mobileView = 'list'"><AppIcon name="chevron" :size="12" />邮件列表</button>
        <template v-if="mail.selectedMessage"><div class="mail-message-header"><div class="mail-message-title"><h3>{{ mail.selectedMessage.subject }}</h3><button class="mail-secondary-button" @click="mail.toggleRead">{{ mail.selectedMessage.read ? '标为未读' : '标为已读' }}</button></div><p class="mail-sender"><strong>{{ mail.selectedMessage.sender }}</strong><span>&lt;{{ mail.selectedMessage.senderAddress }}&gt;</span></p><div class="mail-message-meta"><span>收件人：{{ mail.accountName(mail.selectedMessage.accountId) }}</span><time>{{ mailDate(mail.selectedMessage.receivedAt) }}</time></div></div><MailBody :message="mail.selectedMessage" /></template>
        <div v-else class="mail-reader-empty"><AppIcon name="mail" :size="36" /><h3>暂无邮件</h3><p>选择左侧邮件查看正文</p></div>
      </section>
    </div>
  </MailOverlay>
</template>
