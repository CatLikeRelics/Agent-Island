import { computed, onScopeDispose, ref, watch } from 'vue'
import { acceptHMRUpdate, defineStore } from 'pinia'
import { createMailAccounts, createMailMessages } from '../providers/mailMock'
import type { MailAccount, MailDemo, MailReadFilter } from '../types/mail'
import { recognizeVerification } from '../utils/mail'
import { desktopState, errorText, invoke, isDesktop } from '../desktop/bridge'
import type { MailSync } from '../desktop/bridge'
import type { MailMessage } from '../types/mail'

export const useMailStore = defineStore('mail', () => {
  const now = ref(Date.now())
  const demo = ref<MailDemo>('normal')
  const accounts = ref<MailAccount[]>(isDesktop ? [] : createMailAccounts())
  const messages = ref<MailMessage[]>(isDesktop ? [] : createMailMessages(demo.value, now.value))
  const syncError = ref('')
  const deliveryModes = ref<Record<string, string>>({})
  const deliveryLabel = computed(() => {
    if (!isDesktop || !accounts.value.length) return '自动刷新'
    const modes = accounts.value.map(account => deliveryModes.value[account.id])
    return modes.every(mode => mode === 'idle') ? '实时监听' : modes.some(mode => mode === 'idle') ? '实时 + 自动刷新' : modes.some(mode => mode === 'connecting' || mode === 'reconnecting') ? '监听重连中' : modes.some(mode => mode === 'auth-error') ? '等待连接' : '自动刷新'
  })
  const sourceLabel = computed(() => !isDesktop ? '演示数据' : refreshing.value ? '正在同步' : syncError.value ? '同步异常' : deliveryLabel.value)
  const pendingRead = new Map<string, { version: number; read: boolean }>()
  let readVersion = 0
  const readerOpen = ref(false)
  const accountsOpen = ref(false)
  const selectedMessageId = ref('design')
  const accountFilter = ref('all')
  const readFilter = ref<MailReadFilter>('all')
  const activeCodeId = ref('')
  const refreshing = ref(false)
  const markingAllRead = ref(false)
  const readAllFeedback = ref('')
  const filteredUnreadCount = computed(() => sortedMessages.value.filter(message => !message.read && (accountFilter.value === 'all' || message.accountId === accountFilter.value)).length)
  const simulateConnectionError = ref(false)
  let refreshTimer: ReturnType<typeof setTimeout> | undefined
  const clock = setInterval(() => { now.value = Date.now() }, 1000)
  onScopeDispose(() => { clearInterval(clock); clearTimeout(refreshTimer) })

  const sortedMessages = computed(() => messages.value.filter(message => accounts.value.some(account => account.id === message.accountId)).slice().sort((a, b) => Date.parse(b.receivedAt) - Date.parse(a.receivedAt)))
  const hasMail = computed(() => sortedMessages.value.length > 0)
  const unreadCount = computed(() => sortedMessages.value.filter(message => !message.read).length)
  const hasUnread = computed(() => unreadCount.value > 0)
  const codes = computed(() => sortedMessages.value.flatMap(message => {
    const code = recognizeVerification(message)
    return code && code.expiresAt > now.value ? [code] : []
  }))
  const activeCode = computed(() => codes.value.find(code => code.messageId === activeCodeId.value) ?? codes.value[0])
  const filteredMessages = computed(() => sortedMessages.value.filter(message =>
    (accountFilter.value === 'all' || message.accountId === accountFilter.value)
    && (readFilter.value === 'all' || message.read === (readFilter.value === 'read'))))
  const selectedMessage = computed(() => sortedMessages.value.find(message => message.id === selectedMessageId.value))
  const dialogOpen = computed(() => readerOpen.value || accountsOpen.value)

  watch(() => codes.value.map(code => code.messageId).join(','), () => {
    if (!codes.value.some(code => code.messageId === activeCodeId.value)) activeCodeId.value = codes.value[0]?.messageId ?? ''
  }, { flush: 'sync', immediate: true })
  watch(() => accounts.value.map(account => account.id).join(','), () => {
    if (accountFilter.value !== 'all' && !accounts.value.some(account => account.id === accountFilter.value)) accountFilter.value = 'all'
  }, { flush: 'sync' })

  function accountName(id: string) { return accounts.value.find(account => account.id === id)?.name ?? '未配置邮箱' }
  function nextCode() {
    const index = codes.value.findIndex(code => code.messageId === activeCode.value?.messageId)
    activeCodeId.value = codes.value[(index + 1) % codes.value.length]?.messageId ?? ''
  }
  function openReader(id?: string) {
    const message = sortedMessages.value.find(item => item.id === id) ?? sortedMessages.value[0]
    selectedMessageId.value = message?.id ?? ''
    if (message) setRead(message, true)
    // Selecting an email from another account should always reveal it in the list.
    if (message && accountFilter.value !== 'all' && accountFilter.value !== message.accountId) accountFilter.value = 'all'
    if (readFilter.value === 'unread') readFilter.value = 'all'
    accountsOpen.value = false
    readerOpen.value = true
  }
  function selectMessage(id: string) {
    const message = messages.value.find(item => item.id === id)
    if (message) { setRead(message, true); selectedMessageId.value = id }
  }
  function setRead(message: MailMessage, read: boolean) {
    if (message.read === read) return
    const previous = message.read; message.read = read
    if (!isDesktop) return
    const version = ++readVersion; pendingRead.set(message.id, { version, read })
    void invoke('mail_set_read', { id: message.id, read }).catch(error => {
      if (pendingRead.get(message.id)?.version === version) {
        const current = messages.value.find(item => item.id === message.id)
        if (current) current.read = previous
        syncError.value = errorText(error)
      }
    }).finally(() => { if (pendingRead.get(message.id)?.version === version) pendingRead.delete(message.id) })
  }
  function toggleRead() { if (selectedMessage.value) setRead(selectedMessage.value, !selectedMessage.value.read) }
  async function markAllRead() {
    if (markingAllRead.value || !filteredUnreadCount.value) return
    markingAllRead.value = true; readAllFeedback.value = ''
    const accountId = accountFilter.value === 'all' ? null : accountFilter.value
    const targets = sortedMessages.value.filter(message => !message.read && (!accountId || message.accountId === accountId))
    const version = ++readVersion
    for (const message of targets) { message.read = true; pendingRead.set(message.id, { version, read: true }) }
    const finish = (successful: string[]) => {
      for (const message of targets) {
        if (pendingRead.get(message.id)?.version !== version) continue
        const current = messages.value.find(item => item.id === message.id)
        if (current && !successful.includes(message.accountId)) current.read = false
        pendingRead.delete(message.id)
      }
    }
    try {
      const result = isDesktop ? await invoke<{ accountIds: string[]; count: number; errors: string[] }>('mail_mark_all_read', { accountId }) : { accountIds: accounts.value.map(account => account.id), count: targets.length, errors: [] }
      finish(result.accountIds)
      readAllFeedback.value = result.errors.length ? `部分邮箱未完成：${result.errors.join('；')}` : `已清除 ${result.count} 封邮件的未读状态`
    } catch (error) { finish([]); readAllFeedback.value = errorText(error) }
    finally { markingAllRead.value = false }
  }
  function openAccounts() { readerOpen.value = false; accountsOpen.value = true }
  function setDemo(value: MailDemo) {
    demo.value = value
    now.value = Date.now()
    activeCodeId.value = ''
    messages.value = createMailMessages(value, now.value).filter(message => accounts.value.some(account => account.id === message.accountId))
    selectedMessageId.value = messages.value.find(message => message.id === 'design')?.id ?? messages.value[0]?.id ?? ''
  }
  async function saveAccount(account: MailAccount, password?: string) {
    if (isDesktop) account = await invoke<MailAccount>('mail_save', { account, password: password || null })
    const index = accounts.value.findIndex(item => item.id === account.id)
    // Whitelist config fields: preview passwords never enter the store or browser storage.
    const saved: MailAccount = { id: account.id, name: account.name.trim(), email: account.email.trim(), host: account.host.trim(), port: account.port, security: account.security, username: account.username.trim() || account.email.trim(), status: account.status }
    if (index >= 0) accounts.value.splice(index, 1, saved)
    else accounts.value.push(saved)
  }
  async function removeAccount(id: string) {
    if (isDesktop) await invoke('mail_delete', { id })
    accounts.value = accounts.value.filter(account => account.id !== id)
    messages.value = messages.value.filter(message => message.accountId !== id)
    if (!selectedMessage.value) selectedMessageId.value = sortedMessages.value[0]?.id ?? ''
  }
  async function refresh() {
    if (refreshing.value || desktopState.backupApplying) return
    refreshing.value = true
    if (isDesktop) {
      try {
        const result = await invoke<MailSync>('mail_refresh')
        accounts.value = result.accounts
        if (result.deliveryModes) deliveryModes.value = result.deliveryModes
        messages.value = result.messages.map(message => pendingRead.has(message.id) ? { ...message, read: pendingRead.get(message.id)!.read } : message)
        syncError.value = result.errors.join('；')
      } catch (error) { syncError.value = errorText(error) }
      finally { refreshing.value = false }
      return
    }
    refreshTimer = setTimeout(() => { refreshing.value = false }, 450)
  }
  function reset() {
    accounts.value = createMailAccounts(); readerOpen.value = false; accountsOpen.value = false
    accountFilter.value = 'all'; readFilter.value = 'all'; simulateConnectionError.value = false
    setDemo('normal')
  }
  return { now, demo, accounts, messages, sortedMessages, hasMail, hasUnread, unreadCount, codes, activeCodeId, activeCode, readerOpen, accountsOpen, dialogOpen, selectedMessageId, selectedMessage, accountFilter, readFilter, filteredMessages, filteredUnreadCount, markingAllRead, readAllFeedback, refreshing, simulateConnectionError, syncError, sourceLabel, deliveryModes, deliveryLabel, accountName, nextCode, openReader, selectMessage, toggleRead, markAllRead, openAccounts, setDemo, saveAccount, removeAccount, refresh, reset }
})

if (import.meta.hot) import.meta.hot.accept(acceptHMRUpdate(useMailStore, import.meta.hot))
