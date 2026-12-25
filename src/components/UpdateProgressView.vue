<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Channel } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { errorText, invoke } from '../desktop/bridge'

type UpdateProgress = { version: string } & (
  | { phase: 'preparing' | 'verifying' | 'installing' }
  | { phase: 'downloading'; downloadedBytes: number; totalBytes: number }
  | { phase: 'failed'; message: string }
)

const progress = ref<UpdateProgress>()
const subscriptionError = ref('')
const download = computed(() => progress.value?.phase === 'downloading' ? progress.value : undefined)
const failure = computed(() => subscriptionError.value || (progress.value?.phase === 'failed' ? progress.value.message : ''))
const stage = computed(() => ({
  preparing: '正在准备下载…',
  downloading: '正在下载安装包…',
  verifying: '正在校验安装包签名…',
  installing: '正在启动安装程序…',
  failed: '更新失败',
})[progress.value?.phase ?? 'preparing'])
const percent = computed(() => {
  if (download.value) return Math.floor(download.value.downloadedBytes / download.value.totalBytes * 100)
  if (progress.value?.phase === 'verifying' || progress.value?.phase === 'installing') return 100
  return undefined
})

function mebibytes(bytes: number) {
  return (bytes / (1024 * 1024)).toFixed(1)
}

onMounted(async () => {
  const onProgress = new Channel<UpdateProgress>()
  onProgress.onmessage = update => { progress.value = update }
  try { await invoke('update_progress_subscribe', { onProgress }) }
  catch (error) { subscriptionError.value = errorText(error) }
})
</script>

<template>
  <main class="update-progress-view" data-theme="dark">
    <h1>{{ progress ? `更新至 v${progress.version}` : 'Agent Island 更新' }}</h1>
    <template v-if="failure">
      <p class="update-error" role="alert">{{ failure }}</p>
      <button class="mail-secondary-button" @click="getCurrentWindow().close()">关闭</button>
    </template>
    <template v-else>
      <p class="update-stage" role="status">{{ stage }}</p>
      <progress class="update-progress-meter" :value="percent" max="100" aria-label="更新进度" />
      <div v-if="download" class="update-progress-details">
        <span>{{ mebibytes(download.downloadedBytes) }} / {{ mebibytes(download.totalBytes) }} MiB</span>
        <strong>{{ percent }}%</strong>
      </div>
    </template>
  </main>
</template>

<style scoped>
.update-progress-view {
  min-height: 100vh;
  padding: 26px 28px;
  background: var(--page-bg);
  color: var(--surface-text);
}
.update-progress-view h1 { margin: 0 0 12px; font-size: 20px; font-weight: 600; }
.update-stage { margin: 0 0 16px; color: var(--surface-muted); font-size: 14px; }
.update-progress-meter { display: block; width: 100%; height: 10px; accent-color: var(--quota-week); }
.update-progress-meter[value] { appearance: none; }
.update-progress-meter::-webkit-progress-bar { background: var(--surface-raised); border-radius: 5px; }
.update-progress-meter::-webkit-progress-value { background: var(--quota-week); border-radius: 5px; }
.update-progress-details {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  margin-top: 11px;
  color: var(--surface-muted);
  font-size: 13px;
  font-variant-numeric: tabular-nums;
}
.update-progress-details strong { color: var(--surface-text); font-weight: 600; }
.update-error { margin: 0 0 16px; color: var(--color-danger); font-size: 14px; overflow-wrap: anywhere; }
</style>
