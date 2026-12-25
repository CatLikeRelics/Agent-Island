<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { errorText, invoke } from '../desktop/bridge'
import { usePreviewStore } from '../stores/preview'

interface UpdateSettings {
  currentVersion: string
  directory: string | null
  enabled: boolean
}

const store = usePreviewStore()
const settings = ref<UpdateSettings>()
const available = ref<string | null>(null)
const busy = ref(false)
const feedback = ref('')

async function run(action: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  feedback.value = ''
  try { await action() }
  catch (error) { feedback.value = errorText(error) }
  finally { busy.value = false }
}

async function check() {
  available.value = null
  const version = await invoke<string | null>('local_update_check')
  available.value = version
  feedback.value = version ? `发现 v${version}，签名校验通过` : '未发现更新版本'
}

function selectDirectory() {
  return run(async () => {
    const path = await invoke<string | null>('local_update_choose_directory')
    if (!path || !settings.value) return
    settings.value.directory = path
    available.value = null
    if (settings.value.enabled) await check()
  })
}

function install() {
  const version = available.value
  if (!version) return
  return run(async () => {
    feedback.value = '正在准备安装并重新校验签名…'
    await store.saveSettings()
    await invoke('local_update_install', { version })
    feedback.value = '正在启动安装程序…'
  })
}

onMounted(() => run(async () => {
  settings.value = await invoke<UpdateSettings>('local_update_settings')
  if (settings.value.directory && settings.value.enabled) await check()
}))
</script>

<template>
  <h3>本地更新 <span v-if="settings">当前版本 v{{ settings.currentVersion }}</span></h3>
  <p v-if="settings" class="update-directory" :title="settings.directory ?? undefined">
    {{ settings.directory ?? '选择包含版本号子目录的 release 目录' }}
  </p>
  <div v-if="settings" class="update-actions">
    <button class="mail-secondary-button" :disabled="busy" @click="selectDirectory">
      {{ settings.directory ? '更换目录' : '选择目录' }}
    </button>
    <button v-if="settings.directory && settings.enabled" class="mail-secondary-button" :disabled="busy" @click="run(check)">检查更新</button>
    <button v-if="available" class="mail-primary-button" :disabled="busy" @click="install">安装并重启</button>
  </div>
  <p class="native-feedback update-feedback" role="status" aria-live="polite">
    {{ feedback || (busy ? '正在读取本地更新…' : settings && !settings.enabled ? '请使用已签名的安装版检查更新' : '') }}
  </p>
</template>

<style scoped>
.update-directory { margin: 0 0 8px; color: var(--surface-muted); overflow-wrap: anywhere; user-select: text; }
.update-actions { display: flex; flex-wrap: wrap; gap: 6px; }
.update-feedback { margin: 7px 0 0; }
.update-feedback:empty { display: none; }
</style>
