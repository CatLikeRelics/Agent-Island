<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { errorText, invoke } from '../desktop/bridge'
import { usePreviewStore } from '../stores/preview'

interface GitHubSettings {
  currentVersion: string
  enabled: boolean
}

const store = usePreviewStore()
const settings = ref<GitHubSettings>()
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
  feedback.value = '正在检查 GitHub Release…'
  const version = await invoke<string | null>('github_update_check')
  available.value = version
  feedback.value = version ? `发现 v${version}` : 'GitHub 暂无更新版本'
}

function install() {
  const version = available.value
  if (!version) return
  return run(async () => {
    feedback.value = `正在下载 v${version} 并校验签名…`
    await store.saveSettings()
    await invoke('github_update_install', { version })
    feedback.value = '正在启动安装程序…'
  })
}

onMounted(() => run(async () => {
  settings.value = await invoke<GitHubSettings>('github_update_settings')
}))
</script>

<template>
  <h3>GitHub 更新 <span v-if="settings">当前版本 v{{ settings.currentVersion }}</span></h3>
  <template v-if="settings?.enabled">
    <div class="github-update-actions">
      <button class="mail-secondary-button" :disabled="busy" @click="run(check)">检查更新</button>
      <button v-if="available" class="mail-primary-button" :disabled="busy" @click="install">下载并重启安装</button>
    </div>
  </template>
  <p class="native-feedback github-update-feedback" role="status">
    {{ feedback || (settings && !settings.enabled ? '请使用已签名的安装版检查更新' : '') }}
  </p>
</template>

<style scoped>
.github-update-actions { display: flex; flex-wrap: wrap; gap: 6px; }
.github-update-feedback { margin: 7px 0 0; }
.github-update-feedback:empty { display: none; }
</style>
