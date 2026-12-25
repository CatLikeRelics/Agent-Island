<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { errorText, invoke, mijiaPlug, type MijiaPlugConfig } from '../desktop/bridge'
import { useMijiaPowerStore } from '../stores/mijiaPower'
import AppIcon from './AppIcon.vue'

type DiagnosticSummary = { path: string; available: number; total: number; error: string | null }
const connectionHelpUrl = 'https://github.com/PiotrMachowski/Xiaomi-cloud-tokens-extractor'

const name = ref(mijiaPlug.name)
const ip = ref(mijiaPlug.ip ?? '')
const token = ref('')
const busy = ref(false)
const configExpanded = ref(mijiaPlug.enabled && !mijiaPlug.tokenConfigured)
const feedback = ref('')
const report = ref<DiagnosticSummary>()
const power = useMijiaPowerStore()
const helpOpen = ref(false)
const helpAbove = ref(false)
const helpArea = ref<HTMLElement>()
const helpButton = ref<HTMLButtonElement>()
const helpTip = ref<HTMLElement>()
let helpCloseTimer: ReturnType<typeof setTimeout> | undefined

async function showConnectionHelp() {
  clearTimeout(helpCloseTimer)
  if (helpOpen.value) return
  helpOpen.value = true
  await nextTick()
  if (!helpArea.value || !helpTip.value) return
  const anchor = helpArea.value.getBoundingClientRect()
  const bounds = helpArea.value.closest('.detail-scroll')?.getBoundingClientRect()
  const below = Math.min(bounds?.bottom ?? window.innerHeight, window.innerHeight) - anchor.bottom
  const above = anchor.top - Math.max(bounds?.top ?? 0, 0)
  helpAbove.value = helpTip.value.offsetHeight > below && above > below
}

function hideConnectionHelp() {
  clearTimeout(helpCloseTimer)
  helpOpen.value = false
}

function closeHelpAfterLeave() {
  if (helpArea.value?.contains(document.activeElement)) return
  helpCloseTimer = setTimeout(hideConnectionHelp, 150)
}

function closeHelpAfterBlur(event: FocusEvent) {
  const next = event.relatedTarget
  if (next instanceof Node && helpArea.value?.contains(next)) return
  if (!helpArea.value?.matches(':hover')) hideConnectionHelp()
}

function dismissHelpOnOutsidePress(event: PointerEvent) {
  if (helpOpen.value && event.target instanceof Node && !helpArea.value?.contains(event.target)) hideConnectionHelp()
}

function dismissHelpOnEscape(event: KeyboardEvent) {
  if (event.key !== 'Escape' || !helpOpen.value) return
  event.stopPropagation()
  event.preventDefault()
  if (helpTip.value?.contains(document.activeElement)) helpButton.value?.focus()
  hideConnectionHelp()
}

onMounted(() => {
  window.addEventListener('keydown', dismissHelpOnEscape, true)
  window.addEventListener('pointerdown', dismissHelpOnOutsidePress)
})
onBeforeUnmount(() => {
  clearTimeout(helpCloseTimer)
  window.removeEventListener('keydown', dismissHelpOnEscape, true)
  window.removeEventListener('pointerdown', dismissHelpOnOutsidePress)
})

async function openConnectionHelp() {
  try {
    await invoke('open_mail_link', { url: connectionHelpUrl })
  } catch (error) {
    feedback.value = errorText(error)
  }
}

function setConfig(config: MijiaPlugConfig) {
  Object.assign(mijiaPlug, config)
  name.value = config.name
  ip.value = config.ip ?? ''
}

async function toggle() {
  busy.value = true
  feedback.value = ''
  try {
    setConfig(await invoke<MijiaPlugConfig>('mijia_power_configure', { enabled: !mijiaPlug.enabled }))
    token.value = ''
    configExpanded.value = mijiaPlug.enabled && !mijiaPlug.tokenConfigured
    hideConnectionHelp()
    if (mijiaPlug.enabled && mijiaPlug.tokenConfigured) await diagnose()
  } catch (error) {
    feedback.value = errorText(error)
  } finally {
    busy.value = false
  }
}

async function save() {
  busy.value = true
  feedback.value = ''
  try {
    const deviceToken = token.value.trim() || null
    setConfig(await invoke<MijiaPlugConfig>('mijia_power_configure', {
      name: name.value, ip: ip.value, token: deviceToken,
    }))
    if (deviceToken) power.clearReading()
    token.value = ''
    feedback.value = '插座设置已保存'
    await diagnose()
  } catch (error) {
    feedback.value = errorText(error)
  } finally {
    token.value = ''
    busy.value = false
  }
}

async function diagnose() {
  if (power.diagnosing) return
  power.diagnosing = true
  report.value = undefined
  try {
    report.value = await invoke<DiagnosticSummary>('mijia_power_diagnostics')
  } catch (error) {
    feedback.value = errorText(error)
  } finally {
    power.diagnosing = false
  }
}
</script>

<template>
  <div class="setting-row">
    <div><span>米家插座</span><small>局域网读取当前功率</small></div>
    <button type="button" class="toggle" role="switch" aria-label="米家插座功率监测" :aria-checked="mijiaPlug.enabled" :disabled="busy || power.diagnosing" @click="toggle"><span /></button>
  </div>
  <template v-if="mijiaPlug.enabled">
    <div class="mijia-config-heading">
      <button type="button" class="connection-row" aria-controls="mijia-config" :aria-expanded="configExpanded" @click="configExpanded = !configExpanded">
        <AppIcon name="plug" :size="16" />
        <span>插座连接配置</span>
        <AppIcon :name="configExpanded ? 'down' : 'chevron'" :size="14" />
      </button>
      <div ref="helpArea" class="mijia-help-area" @pointerenter="showConnectionHelp" @pointerleave="closeHelpAfterLeave" @focusin="showConnectionHelp" @focusout="closeHelpAfterBlur">
        <button ref="helpButton" type="button" class="icon-button" aria-label="米家插座连接帮助" aria-controls="mijia-help-tip" :aria-expanded="helpOpen" @click="showConnectionHelp">
          <AppIcon name="info" :size="16" />
        </button>
        <div v-show="helpOpen" id="mijia-help-tip" ref="helpTip" class="mijia-help-tip" :class="{ 'is-above': helpAbove }">
          <div class="mijia-help-card">
            <p>按项目说明获取插座的局域网 IP 和 miIO Token。</p>
            <a :href="connectionHelpUrl" @click.prevent="openConnectionHelp">Xiaomi Cloud Tokens Extractor</a>
          </div>
        </div>
      </div>
    </div>
    <form v-show="configExpanded" id="mijia-config" class="native-connection-form mijia-config" @submit.prevent="save">
      <label>插座名称<input v-model="name" maxlength="40" placeholder="米家智能插座 3" /></label>
      <label>局域网 IP<input v-model.trim="ip" required placeholder="例如 192.168.1.50" autocomplete="off" spellcheck="false" /></label>
      <label>设备 Token<input v-model="token" type="password" maxlength="32" autocomplete="new-password" :placeholder="mijiaPlug.tokenConfigured ? '留空保留已保存的 Token' : '32 位十六进制设备 Token'" /></label>
      <div class="native-connection-actions">
        <button class="mail-primary-button" :disabled="busy || power.diagnosing">保存插座</button>
      </div>
    </form>
    <div class="native-connection-actions">
      <button type="button" class="mail-secondary-button" :disabled="busy || power.diagnosing" @click="diagnose">{{ power.diagnosing ? '正在采集…' : '生成诊断日志' }}</button>
    </div>
    <div v-if="report" class="mijia-diagnostic-report" role="status">
      <p>{{ report.error ? '采集失败：' + report.error : `已读取 ${report.available}／${report.total} 项属性` }}</p>
      <p>诊断日志已保存</p>
      <code>{{ report.path }}</code>
    </div>
  </template>
  <p v-if="feedback" class="mijia-settings-feedback" role="status">{{ feedback }}</p>
</template>

<style scoped>
.mijia-config-heading { display: flex; align-items: center; gap: 6px; }
.mijia-config-heading .connection-row { flex: 1; min-width: 0; }
.mijia-help-area { position: relative; flex-shrink: 0; }
.mijia-help-tip { position: absolute; z-index: 5; inset-inline-end: 0; inset-block-start: 100%; width: min(228px, calc(100vw - 48px)); padding-block-start: 4px; }
.mijia-help-tip.is-above { inset-block-start: auto; inset-block-end: 100%; padding-block: 0 4px; }
.mijia-help-card { --panel-opacity: 1; padding: 9px 11px; border: 1px solid var(--surface-border); border-radius: 8px; background: var(--surface-bg); box-shadow: var(--surface-shadow); font-size: 12px; line-height: 1.5; color: var(--surface-text); }
.mijia-help-card a { display: inline-block; margin-top: 5px; color: var(--surface-text); text-decoration: underline; text-underline-offset: 2px; }
.mijia-config { margin-top: 6px; }
.mijia-diagnostic-report, .mijia-settings-feedback { color: var(--surface-muted); font-size: 12px; line-height: 1.5; }
.mijia-diagnostic-report code { color: var(--surface-text); overflow-wrap: anywhere; user-select: text; }
</style>
