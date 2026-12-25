<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, reactive, ref, watch } from 'vue'
import { useMailStore } from '../stores/mail'
import type { MailAccount } from '../types/mail'
import AppIcon from './AppIcon.vue'
import MailOverlay from './MailOverlay.vue'
import { errorText, invoke, isDesktop } from '../desktop/bridge'

const mail = useMailStore()
const form = ref<HTMLFormElement>()
const editingId = ref<string | null>(null)
const formVisible = ref(false)
const listFeedback = ref('')
const draft = reactive({ name: '', email: '', host: '', port: 993, security: 'TLS' as MailAccount['security'], username: '', password: '' })
const showPassword = ref(false)
const feedback = ref('')
const feedbackError = ref(false)
const testing = ref(false)
const tested = ref<MailAccount['status']>('unchecked')
const testedSignature = ref('')
const signature = computed(() => JSON.stringify([draft.email, draft.host, draft.port, draft.security, draft.username, draft.password]))
let testTimer: ReturnType<typeof setTimeout> | undefined
let editorOpener: HTMLElement | null = null
function edit(account?: MailAccount) {
  editorOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null
  clearTimeout(testTimer); testing.value = false; feedback.value = ''; feedbackError.value = false; showPassword.value = false
  listFeedback.value = ''; formVisible.value = true
  editingId.value = account?.id ?? null
  Object.assign(draft, { name: account?.name ?? '', email: account?.email ?? '', host: account?.host ?? '', port: account?.port ?? 993, security: account?.security ?? 'TLS', username: account?.username ?? '', password: '' })
  tested.value = account?.status ?? 'unchecked'; testedSignature.value = signature.value
  nextTick(() => form.value?.querySelector('input')?.focus())
}
function closeEditor() {
  clearTimeout(testTimer); testing.value = false; formVisible.value = false; editingId.value = null
  draft.password = ''; showPassword.value = false; feedback.value = ''; feedbackError.value = false
  if (mail.accountsOpen) nextTick(() => { if (editorOpener?.isConnected) editorOpener.focus() })
}
watch(() => mail.accountsOpen, () => {
  closeEditor(); listFeedback.value = ''; editorOpener = null
})
function valid() {
  feedback.value = ''
  if (!form.value?.reportValidity()) return false
  if (mail.accounts.some(account => account.id !== editingId.value && account.email.toLowerCase() === draft.email.trim().toLowerCase())) { feedback.value = '这个邮箱已添加，请编辑现有账号'; feedbackError.value = true; return false }
  return true
}
async function testConnection() {
  if (!valid()) return
  testing.value = true; feedbackError.value = false
  const currentSignature = signature.value
  if (isDesktop) {
    try {
      await invoke('mail_test', { account: { id: editingId.value ?? 'test', name: draft.name, email: draft.email, host: draft.host, port: draft.port, security: draft.security, username: draft.username || draft.email, status: 'unchecked' }, password: draft.password || null })
      if (signature.value !== currentSignature || !formVisible.value || !mail.accountsOpen) return
      tested.value = 'ready'; testedSignature.value = currentSignature; feedback.value = '连接成功'
    } catch (error) {
      if (signature.value !== currentSignature || !formVisible.value || !mail.accountsOpen) return
      tested.value = 'error'; testedSignature.value = currentSignature; feedback.value = errorText(error); feedbackError.value = true
    } finally { testing.value = false }
    return
  }
  testTimer = setTimeout(() => {
    testing.value = false
    if (signature.value !== currentSignature) return
    tested.value = mail.simulateConnectionError ? 'error' : 'ready'
    testedSignature.value = currentSignature
    feedbackError.value = tested.value === 'error'
    feedback.value = tested.value === 'ready' ? '模拟连接成功' : '模拟连接失败，请检查服务器或授权码'
  }, 450)
}
async function save() {
  if (!valid()) return
  const id = editingId.value ?? `mail-${crypto.randomUUID()}`
  testing.value = true
  try {
    await mail.saveAccount({ id, name: draft.name, email: draft.email, host: draft.host, port: draft.port, security: draft.security, username: draft.username, status: signature.value === testedSignature.value ? tested.value : 'unchecked' }, draft.password)
    closeEditor(); listFeedback.value = isDesktop ? '邮箱账号已保存' : '已保存到本次预览'
    if (isDesktop) void mail.refresh()
  } catch (error) { feedback.value = errorText(error); feedbackError.value = true }
  finally { testing.value = false }
}
async function remove(id: string) {
  try { await mail.removeAccount(id); if (editingId.value === id) closeEditor() }
  catch (error) { listFeedback.value = errorText(error); feedbackError.value = true }
}
onBeforeUnmount(() => { clearTimeout(testTimer); draft.password = '' })
</script>

<template>
  <MailOverlay :open="mail.accountsOpen" label="邮箱账号配置" variant="mail-accounts-dialog" @close="mail.accountsOpen = false">
    <header class="mail-dialog-header"><div><AppIcon name="settings" :size="17" /><h2>邮箱账号</h2><span class="mail-demo-label">{{ isDesktop ? 'IMAP' : '演示配置' }}</span></div><button class="icon-button" aria-label="关闭邮箱账号配置" @click="mail.accountsOpen = false"><AppIcon name="close" :size="18" /></button></header>
    <div class="mail-accounts-body" :class="{ 'is-editing': formVisible }">
      <section class="mail-account-manager" aria-label="已配置邮箱">
        <div class="mail-account-manager-heading"><h3>已配置邮箱 <span>{{ mail.accounts.length }}</span></h3><button class="mail-secondary-button" @click="edit()"><AppIcon name="plus" :size="13" />添加账号</button></div>
        <div class="mail-account-rows">
          <article v-for="account in mail.accounts" :key="account.id" class="mail-account-row" :class="{ selected: editingId === account.id }"><button class="mail-account-select" :aria-label="`编辑邮箱 ${account.name}`" @click="edit(account)"><AppIcon name="mail" :size="20" /><span><strong>{{ account.name }}</strong><small>{{ account.email }}</small><span class="mail-connection-status" :class="account.status"><i />{{ account.status === 'ready' ? isDesktop ? '已连接' : '演示已连接' : account.status === 'error' ? '连接失败' : '待测试' }}</span></span></button><button class="icon-button" :aria-label="`删除邮箱 ${account.name}`" @click="remove(account.id)"><AppIcon name="trash" :size="14" /></button></article>
          <p v-if="!mail.accounts.length" class="mail-list-empty">尚未配置邮箱，添加一个账号开始预览。</p>
        </div>
        <p v-if="listFeedback" class="mail-account-list-feedback" :class="{ error: feedbackError }" role="status">{{ listFeedback }}</p>
        <div class="mail-account-notice"><AppIcon name="info" :size="15" /><p>验证码有效期<span>自动识别邮件中的有效期，无法识别时默认 5 分钟。</span></p></div>
      </section>
      <form v-if="formVisible" ref="form" class="mail-account-form" aria-label="邮箱账号表单" @submit.prevent="save"><h3>{{ editingId ? '编辑邮箱账号' : '添加邮箱账号' }}</h3><label>显示名称<input v-model="draft.name" name="displayName" required maxlength="40" placeholder="例如：工作邮箱" autocomplete="off" /></label><label>邮箱地址<input v-model.trim="draft.email" name="email" required type="email" placeholder="work@example.com" autocomplete="off" /></label><label>IMAP 服务器<input v-model.trim="draft.host" name="host" required pattern="[^\s/:]+" placeholder="imap.example.com" autocomplete="off" /></label><div class="mail-form-pair"><label>端口<input v-model.number="draft.port" name="port" required type="number" min="1" max="65535" /></label><label>加密方式<select v-model="draft.security" name="security"><option value="TLS">TLS</option><option value="STARTTLS">STARTTLS</option></select></label></div><label>用户名<input v-model.trim="draft.username" name="username" :placeholder="draft.email || '默认使用邮箱地址'" autocomplete="off" /></label><label>密码／授权码<span class="mail-password-field"><input v-model="draft.password" name="password" :type="showPassword ? 'text' : 'password'" :required="isDesktop && !editingId" :placeholder="isDesktop ? editingId ? '留空保留已保存的密码' : '输入邮箱密码或授权码' : '预览可留空'" autocomplete="new-password" /><button type="button" class="icon-button" :aria-label="showPassword ? '隐藏授权码' : '显示授权码'" :aria-pressed="showPassword" @click="showPassword = !showPassword"><AppIcon name="eye" :size="16" /></button></span></label><p class="mail-form-hint">{{ isDesktop ? '密码安全保存在 Windows 凭据管理器中，留空可保留已有密码。' : '演示配置仅保留在本次预览中，不连接服务器或保存密码。' }}</p><p class="mail-form-feedback" :class="{ error: feedbackError }" role="status">{{ feedback }}</p><div class="mail-form-actions"><button type="button" class="mail-secondary-button" @click="closeEditor">取消</button><button type="button" class="mail-secondary-button" :disabled="testing" @click="testConnection"><AppIcon :name="testing ? 'refresh' : 'check'" :size="14" />{{ testing ? isDesktop ? '连接中…' : '模拟测试中…' : '测试连接' }}</button><button type="submit" class="mail-primary-button" :disabled="testing">保存账号</button></div></form>
    </div>
  </MailOverlay>
</template>
