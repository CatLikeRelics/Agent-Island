<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import AppIcon from './AppIcon.vue'
import MailOverlay from './MailOverlay.vue'
import { desktopState, errorText, invoke } from '../desktop/bridge'
import { useMailStore } from '../stores/mail'
import { usePreviewStore } from '../stores/preview'
import type { MailAccount } from '../types/mail'
import type { PreviewSettings } from '../types/quota'

interface ExportAccount { id: string; name: string; email: string; host: string; hasSecret: boolean }
interface ExportSummary { deepseek: boolean; accounts: ExportAccount[] }
interface PickedFile { operationId: string; name: string }
interface ImportAccount {
  index: number
  name: string
  email: string
  host: string
  username: string
  port: number
  security: string
  hasSecret: boolean
  existingId: string | null
  existingName: string | null
  existingHasSecret: boolean
}
interface ImportSummary {
  operationId: string
  settings: boolean
  deepseek: boolean
  deepseekConflict: boolean
  accounts: ImportAccount[]
}
interface ImportResult {
  settings: PreviewSettings
  accounts: MailAccount[]
  deepseekConfigured: boolean
  updatedAccounts: string[]
  deepseekChanged: boolean
}

const store = usePreviewStore()
const mail = useMailStore()
const tab = ref<'export' | 'import'>('export')
const busy = ref(false)
const error = ref('')
const feedback = ref('')
const inventory = ref<ExportSummary>()
const exportSettings = ref(true)
const exportDeepseek = ref(false)
const exportAccounts = ref<string[]>([])
const exportPassword = ref('')
const confirmPassword = ref('')
const picked = ref<PickedFile>()
const password = ref('')
const preview = ref<ImportSummary>()
const importSettings = ref(false)
const importDeepseek = ref(false)
const importAccounts = ref<number[]>([])
const canExport = computed(() => inventory.value && (exportSettings.value || exportDeepseek.value || exportAccounts.value.length))
const canImport = computed(() => preview.value && (importSettings.value || importDeepseek.value || importAccounts.value.length))

async function perform(action: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  feedback.value = ''
  try { await action() }
  catch (cause) { error.value = errorText(cause) }
  finally { busy.value = false }
}

async function loadInventory() {
  inventory.value = await invoke<ExportSummary>('backup_summary')
  exportSettings.value = true
  exportDeepseek.value = inventory.value.deepseek
  exportAccounts.value = inventory.value.accounts.map(account => account.id)
}

function resetImport() {
  const id = picked.value?.operationId
  picked.value = undefined
  preview.value = undefined
  password.value = ''
  if (id) void invoke('backup_cancel', { operationId: id }).catch(() => {})
}

function close() {
  if (busy.value) return
  resetImport()
  exportPassword.value = ''
  confirmPassword.value = ''
  desktopState.backupOpen = false
}

watch(() => desktopState.backupOpen, open => {
  if (open) {
    tab.value = 'export'
    inventory.value = undefined
    void perform(loadInventory)
  }
})

function changeTab(value: 'export' | 'import') {
  if (tab.value === value || busy.value) return
  tab.value = value
  error.value = ''
  feedback.value = ''
  exportPassword.value = ''
  confirmPassword.value = ''
  resetImport()
  if (value === 'export' && !inventory.value) void perform(loadInventory)
}

function exportBackup() {
  if (!canExport.value) return
  if (exportPassword.value !== confirmPassword.value) {
    error.value = '两次输入的备份密码不一致。'
    return
  }
  void perform(async () => {
    const request = invoke<boolean>('backup_export', {
      password: exportPassword.value,
      selection: { settings: exportSettings.value, deepseek: exportDeepseek.value, accounts: [...exportAccounts.value] },
    })
    exportPassword.value = ''
    confirmPassword.value = ''
    if (await request) feedback.value = '加密备份已保存。'
  })
}

function pickFile() {
  void perform(async () => {
    const file = await invoke<PickedFile | null>('backup_pick')
    if (!file) return
    resetImport()
    picked.value = file
  })
}

function unlock() {
  if (!picked.value) return
  const operationId = picked.value.operationId
  void perform(async () => {
    const request = invoke<ImportSummary>('backup_preview', { operationId, password: password.value })
    password.value = ''
    const result = await request
    preview.value = result
    importSettings.value = result.settings
    importDeepseek.value = result.deepseek && !result.deepseekConflict
    importAccounts.value = result.accounts.filter(account => !account.existingId).map(account => account.index)
  })
}

function applyBackup() {
  if (!canImport.value || !preview.value) return
  const current = preview.value
  const accounts = current.accounts.filter(account => importAccounts.value.includes(account.index))
  void perform(async () => {
    desktopState.backupApplying = true
    try {
      const result = await invoke<ImportResult>('backup_apply', {
        operationId: current.operationId,
        selection: {
          settings: importSettings.value, deepseek: importDeepseek.value, overwriteDeepseek: current.deepseekConflict && importDeepseek.value,
          accounts: accounts.map(account => ({ index: account.index, overwrite: account.existingId !== null })),
        },
      })
      desktopState.deepseekConfigured = result.deepseekConfigured
      store.applyMigratedSettings(result.settings, result.deepseekChanged)
      mail.accounts = result.accounts
      mail.messages = mail.messages.filter(message => !result.updatedAccounts.includes(message.accountId))
      mail.deliveryModes = Object.fromEntries(Object.entries(mail.deliveryModes).filter(([id]) => !result.updatedAccounts.includes(id)))
      inventory.value = undefined
      resetImport()
      feedback.value = '导入成功，正在刷新额度和邮件。'
    } catch (cause) {
      preview.value = undefined
      throw cause
    } finally {
      // The settings watcher must see the hydrated state while autosave is paused.
      await nextTick()
      desktopState.backupApplying = false
    }
    void store.refresh()
    void mail.refresh()
  })
}
</script>

<template>
  <MailOverlay :open="desktopState.backupOpen" label="备份与迁移" variant="backup-dialog" @close="close">
    <header class="mail-dialog-header">
      <div><AppIcon name="key" :size="17" /><h2>备份与迁移</h2></div>
      <button class="icon-button" type="button" aria-label="关闭备份与迁移" :disabled="busy" @click="close"><AppIcon name="close" :size="18" /></button>
    </header>
    <div class="backup-content">
      <nav class="mail-read-filters" aria-label="备份操作">
        <button type="button" :class="{ selected: tab === 'export' }" :aria-pressed="tab === 'export'" :disabled="busy" @click="changeTab('export')">加密导出</button>
        <button type="button" :class="{ selected: tab === 'import' }" :aria-pressed="tab === 'import'" :disabled="busy" @click="changeTab('import')">导入备份</button>
      </nav>
      <form v-if="tab === 'export'" @submit.prevent="exportBackup">
        <fieldset v-if="inventory" :disabled="busy">
          <legend>选择备份内容</legend>
          <label class="backup-choice"><input v-model="exportSettings" type="checkbox" />应用设置</label>
          <label v-if="inventory.deepseek" class="backup-choice"><input v-model="exportDeepseek" type="checkbox" />DeepSeek API Key</label>
          <label v-for="account in inventory.accounts" :key="account.id" class="backup-choice">
            <input v-model="exportAccounts" type="checkbox" :value="account.id" />
            <span>{{ account.name }} · {{ account.email }}<small>{{ account.host }}{{ account.hasSecret ? '' : ' · 未保存授权码，仅导出配置' }}</small></span>
          </label>
          <div class="backup-passwords">
            <label>备份密码<input v-model="exportPassword" type="password" autocomplete="new-password" required placeholder="至少 12 个字符" /></label>
            <label>确认密码<input v-model="confirmPassword" type="password" autocomplete="new-password" required /></label>
          </div>
          <p class="backup-help">换电脑时需用同一个密码解锁。忘记密码后无法恢复此备份。</p>
          <button class="mail-primary-button" :disabled="!canExport || busy">{{ busy ? '正在处理…' : '选择保存位置' }}</button>
        </fieldset>
        <button v-else-if="!busy" class="mail-secondary-button" type="button" @click="perform(loadInventory)">重新加载可备份内容</button>
        <p v-else role="status">正在读取可备份内容…</p>
      </form>
      <template v-else>
        <div class="backup-file">
          <button class="mail-secondary-button" type="button" :disabled="busy" @click="pickFile">{{ picked ? '更换文件' : '选择 .aibackup 文件' }}</button>
          <span v-if="picked">{{ picked.name }}</span>
        </div>
        <form v-if="picked && !preview" @submit.prevent="unlock">
          <fieldset :disabled="busy">
            <label class="backup-passwords">备份密码<input v-model="password" type="password" autocomplete="current-password" required /></label>
            <button class="mail-primary-button">{{ busy ? '正在解密…' : '解锁并预览' }}</button>
          </fieldset>
        </form>
        <form v-if="preview" @submit.prevent="applyBackup">
          <fieldset :disabled="busy">
            <legend>选择要导入的内容</legend>
            <label v-if="preview.settings" class="backup-choice"><input v-model="importSettings" type="checkbox" />应用设置</label>
            <label v-if="preview.deepseek" class="backup-choice"><input v-model="importDeepseek" type="checkbox" />{{ preview.deepseekConflict ? '覆盖本机 DeepSeek API Key' : 'DeepSeek API Key' }}</label>
            <label v-for="account in preview.accounts" :key="account.index" class="backup-choice">
              <input v-model="importAccounts" type="checkbox" :value="account.index" />
              <span>{{ account.existingId ? '覆盖本机「' + account.existingName + '」' : '添加' }} · {{ account.name }} · {{ account.email }}
                <small>{{ account.host }}:{{ account.port }} · {{ account.security }} · {{ account.username || account.email }}</small>
                <small v-if="!account.hasSecret">{{ account.existingHasSecret ? '备份缺少授权码，将使用本机授权码' : '备份缺少授权码，导入后需补填' }}</small>
              </span>
            </label>
            <button class="mail-primary-button" :disabled="!canImport || busy">{{ busy ? '正在导入…' : '确认导入' }}</button>
          </fieldset>
        </form>
      </template>
      <p v-if="error" class="backup-feedback backup-error" role="alert">{{ error }}</p>
      <p v-if="feedback" class="backup-feedback" role="status">{{ feedback }}</p>
    </div>
  </MailOverlay>
</template>

<style scoped>
.backup-content { overflow: auto; padding: 20px 26px 24px; color: var(--surface-text); font-size: var(--detail-font-body, 14px); }
.backup-content nav { max-width: 320px; margin-bottom: 18px; }
.backup-content fieldset { display: grid; gap: 8px; min-width: 0; padding: 0; border: 0; }
.backup-content legend { margin-bottom: 12px; font-weight: 650; }
.backup-content button { justify-self: start; }
.backup-content nav button { justify-self: stretch; }
.backup-choice { display: flex; align-items: flex-start; gap: 10px; padding: 8px 10px; background: var(--surface-raised); border-radius: 8px; overflow-wrap: anywhere; }
.backup-choice input { margin-top: 3px; accent-color: var(--quota-week); }
.backup-choice small { display: block; color: var(--surface-muted); margin-top: 3px; }
.backup-passwords, .backup-passwords label { display: grid; gap: 6px; }
.backup-passwords { margin: 8px 0; max-width: 440px; }
.backup-passwords input { width: 100%; padding: 8px 10px; border: 1px solid var(--surface-line); border-radius: 8px; background: var(--surface-raised); color: var(--surface-text); }
.backup-file { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-bottom: 16px; overflow-wrap: anywhere; }
.backup-help { color: var(--surface-muted); padding-bottom: 6px; }
.backup-feedback { margin-top: 12px; color: var(--quota-week); }
.backup-error { color: var(--color-danger); }
</style>
