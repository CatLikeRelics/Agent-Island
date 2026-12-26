<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { usePreviewStore } from '../stores/preview'
import type { Theme } from '../types/quota'
import type { QuotaSnapshot } from '../types/quota'
import AppIcon from './AppIcon.vue'
import ProviderIcon from './ProviderIcon.vue'
import DetailTriggerControl from './DetailTriggerControl.vue'
import MijiaPlugSettings from './MijiaPlugSettings.vue'
import GitHubUpdateSettings from './GitHubUpdateSettings.vue'
import { useMailStore } from '../stores/mail'
import { desktopState, errorText, invoke, isDesktop, type CodexReport } from '../desktop/bridge'

const store = usePreviewStore()
const mail = useMailStore()
const applied = ref(false)
const connection = ref<'codex' | 'deepseek' | null>(null)
const apiKey = ref('')
const codexExecutable = ref(desktopState.codexExecutable)
const codexHome = ref(desktopState.codexHome)
const connecting = ref(false)
const connectionFeedback = ref('')
const codexSources = { manual: '手动路径', desktop: '正在运行的桌面组件', store: '微软商店', runtime: 'OpenAI 运行时', cli: 'Codex CLI' }
const codexStages = { discovery: '查找组件', launch: '启动组件', protocol: '连接 App Server', login: '检查 ChatGPT 登录', quota: '查询额度' }
const themes: Array<{ id: Theme; label: string }> = [{ id: 'glass', label: '玻璃' }, { id: 'dark', label: '深色' }, { id: 'light', label: '浅色' }, { id: 'gradient', label: '渐变' }]
const memoSettingSaving = ref(false)
async function toggleMemos() {
  const enabled = !store.settings.memoEnabled
  if (!isDesktop) { store.settings.memoEnabled = enabled; return }
  memoSettingSaving.value = true
  try {
    await invoke('settings_save', { settings: { ...store.settings, memoEnabled: enabled } })
    store.settings.memoEnabled = enabled
    desktopState.settingsError = ''
  } catch (error) { desktopState.settingsError = errorText(error) }
  finally { memoSettingSaving.value = false }
}
let appliedTimer: ReturnType<typeof setTimeout> | undefined
async function applySettings() {
  if (isDesktop) { try { await store.saveSettings() } catch { return } }
  applied.value = true
  clearTimeout(appliedTimer)
  appliedTimer = setTimeout(() => { applied.value = false }, 2200)
}
async function saveConnection() {
  connecting.value = true; connectionFeedback.value = ''
  try {
    if (connection.value === 'deepseek') {
      await invoke('deepseek_key_save', { key: apiKey.value }); apiKey.value = ''; desktopState.deepseekConfigured = true
    } else {
      await invoke('codex_config_save', { executable: codexExecutable.value.trim(), home: codexHome.value.trim() })
      desktopState.codexExecutable = codexExecutable.value.trim(); desktopState.codexHome = codexHome.value.trim()
      await updateCodex()
      return
    }
    await store.refresh()
    connectionFeedback.value = (connection.value === 'deepseek' ? store.deepseek.error : store.codex.error) ?? '连接成功，数据已更新'
  } catch (error) { connectionFeedback.value = errorText(error) }
  finally { connecting.value = false }
}
async function updateCodex() {
  const { report, snapshot } = await invoke<{ report: CodexReport; snapshot: QuotaSnapshot }>('codex_retest')
  desktopState.codexReport = report
  desktopState.codexDetected = report.path ?? ''
  store.setSnapshot(snapshot)
}
async function retestCodex() {
  connecting.value = true
  connectionFeedback.value = ''
  try { await updateCodex() }
  catch (error) { connectionFeedback.value = errorText(error) }
  finally { connecting.value = false }
}
async function openBackup() {
  try {
    await store.saveSettings()
    desktopState.backupOpen = true
  } catch { /* The settings footer reports the failure. */ }
}
async function removeKey() {
  try { await invoke('deepseek_key_delete'); desktopState.deepseekConfigured = false; apiKey.value = ''; await store.refresh(); connectionFeedback.value = '已移除 API Key' }
  catch (error) { connectionFeedback.value = errorText(error) }
}
onBeforeUnmount(() => clearTimeout(appliedTimer))
</script>

<template>
  <div class="settings-content">
    <section class="settings-section">
      <h3>外观 <span>让它融入你的桌面</span></h3>
      <div class="settings-theme-grid">
        <button v-for="theme in themes" :key="theme.id" class="settings-theme" :class="{ selected: store.settings.theme === theme.id }" :aria-pressed="store.settings.theme === theme.id" @click="store.setTheme(theme.id)">
          <span class="theme-preview" :class="`swatch-${theme.id}`"><span /><AppIcon v-if="store.settings.theme === theme.id" name="check" :size="14" /></span>{{ theme.label }}
        </button>
      </div>
      <label class="range-row"><span>面板不透明度</span><output>{{ store.settings.opacity }}%</output><input v-model.number="store.settings.opacity" type="range" min="65" max="100" aria-label="面板不透明度" /></label>
      <button class="display-settings-entry" @click="store.openDisplayEditor('detail')"><span class="display-entry-icon">Aa</span><span><strong>字体与邮件窗口</strong><small>字号、阅读比例与窗口尺寸</small></span><AppIcon name="chevron" :size="15" /></button>
      <button class="display-settings-entry dock-settings-entry" @click="store.openDisplayEditor('dock')"><span class="display-entry-icon">Aa</span><span><strong>吸附面板字体</strong><small>顶部与左右吸附布局独立调整</small></span><AppIcon name="chevron" :size="15" /></button>
      <button class="display-settings-entry usage-settings-entry" @click="store.openDisplayEditor('usage')"><span class="display-entry-icon">Aa</span><span><strong>统计窗口字号</strong><small>热力图、图表与标题独立调整</small></span><AppIcon name="chevron" :size="15" /></button>
    </section>
    <section class="settings-section">
      <h3>窗口与刷新</h3>
      <div class="detail-trigger-setting"><span>详情打开方式</span><DetailTriggerControl /><small>{{ store.settings.detailTrigger === 'hover' ? '停留片刻后展开，可移入详情继续操作' : '点击胶囊展开，再次点击收起' }}</small></div>
      <div class="setting-row"><div><span>胶囊置顶</span><small>收起为胶囊时保持在其他窗口前方</small></div><button class="toggle" role="switch" :aria-checked="store.settings.alwaysOnTop" aria-label="胶囊置顶" @click="store.settings.alwaysOnTop = !store.settings.alwaysOnTop"><span /></button></div>
      <div class="setting-row"><div><span>{{ store.settings.detailTrigger === 'hover' ? '离开后自动收起' : '点击外部收起' }}</span><small>固定详情时保持展开</small></div><button class="toggle" role="switch" :aria-checked="store.settings.autoCollapse" :aria-label="store.settings.detailTrigger === 'hover' ? '离开后自动收起' : '点击外部收起'" @click="store.settings.autoCollapse = !store.settings.autoCollapse"><span /></button></div>
      <div class="setting-row"><div><span>开机启动</span><small>{{ isDesktop ? '登录 Windows 时启动灵动窗' : '应用阶段生效' }}</small></div><button class="toggle" role="switch" :aria-checked="store.settings.autostart" aria-label="开机启动" @click="store.settings.autostart = !store.settings.autostart"><span /></button></div>
      <div class="setting-row"><div><span>全屏时自动隐藏</span><small>游戏或其他应用全屏时隐藏，退出后恢复</small></div><button class="toggle" role="switch" :aria-checked="store.settings.hideInFullscreen" aria-label="全屏时自动隐藏" @click="store.settings.hideInFullscreen = !store.settings.hideInFullscreen"><span /></button></div>
      <label class="setting-row"><span>额度刷新</span><span class="select-wrap"><select v-model.number="store.settings.refreshSeconds" aria-label="额度刷新间隔"><option :value="30">每 30 秒</option><option :value="60">每 1 分钟</option><option :value="300">每 5 分钟</option><option :value="600">每 10 分钟</option></select><AppIcon name="down" :size="12" /></span></label>
      <label class="setting-row"><span>邮箱轮询<small>IDLE 实时监听的兜底刷新</small></span><span class="select-wrap"><select v-model.number="store.settings.mailRefreshSeconds" aria-label="邮箱刷新间隔"><option :value="30">每 30 秒</option><option :value="60">每 1 分钟</option><option :value="300">每 5 分钟</option><option :value="600">每 10 分钟</option></select><AppIcon name="down" :size="12" /></span></label>
    </section>
    <section class="settings-section">
      <h3>备忘录</h3>
      <div class="setting-row"><div><span>启用备忘录</span><small>在灵动窗中显示置顶和最近备忘录</small></div><button class="toggle" role="switch" :aria-checked="store.settings.memoEnabled" aria-label="启用备忘录" :disabled="memoSettingSaving" @click="toggleMemos"><span /></button></div>
    </section>
    <section class="settings-section connection-section">
      <h3>数据连接 <span>{{ isDesktop ? '本机与已配置的账户' : '当前使用演示数据' }}</span></h3>
      <button class="connection-row" @click="connection = connection === 'codex' ? null : 'codex'; connectionFeedback = ''"><ProviderIcon provider="codex" :size="22" /><span>Codex<small>本地日志 + 主动查询</small></span><span class="connection-tag">{{ isDesktop ? desktopState.codexReport?.status === 'ready' ? '已连接' : '查看配置' : '待接入' }}</span><AppIcon name="chevron" :size="14" /></button>
      <button class="connection-row" @click="connection = connection === 'deepseek' ? null : 'deepseek'"><ProviderIcon provider="deepseek" :size="23" /><span>DeepSeek<small>官方余额 API</small></span><span class="connection-tag">{{ isDesktop ? desktopState.deepseekConfigured ? '已配置' : '未配置' : '待接入' }}</span><AppIcon name="chevron" :size="14" /></button>
      <button class="connection-row" aria-label="管理邮箱账号" @click="mail.openAccounts"><AppIcon name="mail" :size="22" /><span>邮箱 IMAP<small>自定义名称 · 多账号管理</small></span><span class="connection-tag">{{ mail.accounts.length }} {{ isDesktop ? '个邮箱' : '个演示账号' }}</span><AppIcon name="chevron" :size="14" /></button>
      <form v-if="connection && isDesktop" class="native-connection-form" @submit.prevent="saveConnection">
        <template v-if="connection === 'deepseek'"><label>DeepSeek API Key<input v-model="apiKey" type="password" autocomplete="new-password" :required="true" placeholder="输入新的 API Key" /></label><p>保存后可在这里更换密钥，已保存的密钥不会显示。</p></template>
        <template v-else>
          <div v-if="desktopState.codexReport" class="codex-detection" role="status">
            <strong>{{ desktopState.codexReport.status === 'ready' ? '额度查询成功' : codexStages[desktopState.codexReport.stage ?? 'discovery'] + '失败' }}</strong>
            <p v-if="desktopState.codexReport.source">{{ codexSources[desktopState.codexReport.source] }}{{ desktopState.codexReport.version ? ' · ' + desktopState.codexReport.version : '' }}</p>
            <code v-if="desktopState.codexReport.path">{{ desktopState.codexReport.path }}</code>
            <p v-if="desktopState.codexReport.message">{{ desktopState.codexReport.message }}</p>
            <p v-if="desktopState.codexReport.warning">{{ desktopState.codexReport.warning }}</p>
          </div>
          <p v-else>使用本机 ChatGPT 登录状态查询额度。</p>
          <label>手动程序路径<input v-model="codexExecutable" placeholder="留空自动检测" /></label>
          <label>Codex 数据目录<input v-model="codexHome" placeholder="留空使用本机默认目录" /></label>
        </template>
        <p v-if="connectionFeedback" class="native-feedback" role="status">{{ connectionFeedback }}</p>
        <div class="native-connection-actions">
          <button v-if="connection === 'deepseek' && desktopState.deepseekConfigured" type="button" class="mail-secondary-button" :disabled="connecting" @click="removeKey">移除密钥</button>
          <button v-if="connection === 'codex'" type="button" class="mail-secondary-button" :disabled="connecting" @click="retestCodex">{{ connecting ? '检测中…' : '重新检测并测试' }}</button>
          <button class="mail-primary-button" :disabled="connecting">保存并连接</button>
        </div>
      </form>
      <div v-else-if="connection" class="connection-note"><AppIcon :name="connection === 'codex' ? 'code' : 'key'" :size="15" /><p>{{ connection === 'codex' ? '封装桌面应用后，将通过本机 Codex 登录状态获取额度。' : '封装桌面应用后，在这里配置 API Key，并使用系统安全存储。预览阶段无需输入密钥。' }}</p></div>
    </section>
    <section v-if="isDesktop" class="settings-section"><MijiaPlugSettings /></section>
    <section v-if="isDesktop" class="settings-section"><GitHubUpdateSettings /></section>
    <section v-if="isDesktop" class="settings-section">
      <button class="connection-row" :disabled="connecting" @click="openBackup"><AppIcon name="key" :size="20" /><span>备份与迁移<small>加密导出设置、密钥和邮箱账号</small></span><AppIcon name="chevron" :size="14" /></button>
    </section>
    <button class="apply-button" @click="applySettings"><AppIcon :name="applied ? 'check' : 'sparkles'" :size="15" />{{ isDesktop ? applied ? '设置已保存' : '保存设置' : applied ? '已应用到预览' : '应用到预览' }}</button>
    <p class="settings-footnote" role="status">{{ isDesktop ? desktopState.settingsError || desktopState.startupError || '设置自动保存在本机' : '设置仅作用于本次样式预览' }}</p>
  </div>
</template>

<style scoped>
.codex-detection { display: grid; gap: 5px; }
.codex-detection code { color: var(--surface-muted); font-size: .9em; overflow-wrap: anywhere; user-select: text; }
</style>
