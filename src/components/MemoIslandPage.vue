<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { errorText, isDesktop } from '../desktop/bridge'
import { memoTitle, useMemoStore, type MemoSummary } from '../stores/memos'
import AppIcon from './AppIcon.vue'

const props = defineProps<{ horizontal?: boolean; floating?: boolean }>()
const memos = useMemoStore()
const loadError = ref('')
const ready = ref(false)
const pinned = computed(() => memos.recent.find(note => note.pinned))
const recent = computed(() => {
  const notes = memos.recent.filter(note => note.id !== pinned.value?.id)
  return props.horizontal && !props.floating ? notes.slice(0, 2) : notes
})
let stopped = false
let unlisten: UnlistenFn | undefined

async function refresh() {
  loadError.value = ''
  try { await memos.refresh() }
  catch (error) { loadError.value = errorText(error) }
  finally { ready.value = true }
}
onMounted(async () => {
  if (isDesktop) {
    try {
      unlisten = await listen<MemoSummary>('memo-changed', event => memos.accept(event.payload))
      if (stopped) { unlisten(); return }
    } catch (error) { loadError.value = errorText(error) }
  }
  if (!stopped) await refresh()
})
onBeforeUnmount(() => { stopped = true; unlisten?.() })
</script>

<template>
  <div class="memo-island-page" :class="{ 'memo-horizontal': horizontal && !floating }">
    <div v-if="!ready && !memos.recent.length" class="memo-island-empty" role="status">正在读取备忘录…</div>
    <div v-else-if="!memos.recent.length" class="memo-island-empty">
      <AppIcon name="note" :size="20" />
      <p>{{ loadError || '暂无备忘录' }}</p>
      <button v-if="loadError" class="memo-open-button" @click="refresh">重试</button>
      <button v-else class="memo-open-button" :disabled="memos.opening" @click="memos.open()"><AppIcon name="plus" :size="13" />打开备忘录</button>
    </div>
    <template v-else>
      <button v-if="pinned" class="memo-pinned-card" :disabled="memos.opening" :aria-label="'打开备忘录：' + memoTitle(pinned)" @click="memos.open(pinned.id)">
        <span><AppIcon name="pin" :size="13" />置顶</span>
        <strong>{{ memoTitle(pinned) }}</strong>
        <small v-if="pinned.preview">{{ pinned.preview }}</small>
      </button>
      <div class="memo-recent">
        <div class="memo-recent-heading"><span>最近</span><button class="memo-open-button" :disabled="memos.opening" @click="memos.open()">全部<AppIcon name="chevron" :size="11" /></button></div>
        <button v-for="note in recent" :key="note.id" class="memo-island-row" :disabled="memos.opening" :aria-label="'打开备忘录：' + memoTitle(note)" @click="memos.open(note.id)">
          <AppIcon name="note" :size="13" /><span>{{ memoTitle(note) }}</span><AppIcon name="chevron" :size="12" />
        </button>
        <p v-if="!recent.length" class="memo-no-recent">暂无其他备忘录</p>
      </div>
    </template>
    <p v-if="memos.openError" class="memo-error" role="alert">{{ memos.openError }}</p>
  </div>
</template>
