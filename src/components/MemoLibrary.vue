<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { errorText, invoke } from '../desktop/bridge'
import { memoTitle, useMemoStore, type MemoAppearance, type MemoDraft, type MemoInit } from '../stores/memos'
import { useMemoAutosave } from '../composables/useMemoAutosave'
import { usePreviewStore } from '../stores/preview'
import AppIcon from './AppIcon.vue'
import MemoEditor from './MemoEditor.vue'

const props = defineProps<{ standalone?: boolean; initialId?: string }>()
const emit = defineEmits<{ close: [] }>()
const memos = useMemoStore()
const preview = usePreviewStore()
const appearance = ref<MemoAppearance>({ theme: 'glass', opacity: 94, enabled: true })
const draft = ref<MemoDraft>()
const query = ref('')
const ready = ref(false)
const navigating = ref(false)
const closing = ref(false)
const maximized = ref(false)
const loadError = ref('')
const titleInput = ref<HTMLInputElement>()
const { status, error: saveError, queue, flush } = useMemoAutosave(memos.save)
const disableEditing = computed(() => navigating.value || closing.value)
const matches = ref<Set<string> | null>(null)
const searching = ref(false)
const visible = computed(() => query.value.trim() ? memos.recent.filter(note => matches.value?.has(note.id)) : memos.recent)
watch([query, () => memos.recent], ([value], _previous, cleanup) => {
  const term = value.trim()
  if (!term) { matches.value = null; searching.value = false; return }
  let canceled = false
  searching.value = true
  const timer = setTimeout(async () => {
    try {
      const ids = await memos.search(term)
      if (!canceled) matches.value = new Set(ids)
    } catch (error) { if (!canceled) loadError.value = errorText(error) }
    finally { if (!canceled) searching.value = false }
  }, 140)
  cleanup(() => { canceled = true; clearTimeout(timer) })
})
const noteGroups = computed(() => [
  { label: '置顶', notes: visible.value.filter(note => note.pinned) },
  { label: '最近', notes: visible.value.filter(note => !note.pinned) },
].filter(group => group.notes.length))
const saved = computed(() => memos.recent.find(note => note.id === draft.value?.id))
const editedDate = computed(() => saved.value ? new Intl.DateTimeFormat('zh-CN', { month: 'long', day: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(saved.value.updatedAt)) : '')
const statusText = computed(() => status.value === 'error' ? '保存失败' : status.value === 'saved' ? saved.value ? '已保存' : '新备忘录' : '正在保存…')
let incomingSelection: string | undefined
let navigation = 0
let disposed = false
const unlisteners: UnlistenFn[] = []
const resizeEdges = ['North', 'South', 'East', 'West', 'NorthEast', 'NorthWest', 'SouthEast', 'SouthWest'] as const

function stageSave() { if (draft.value) queue(draft.value) }
function bodyChanged(html: string, text: string) {
  if (draft.value) { draft.value.html = html; draft.value.text = text; draft.value.preview = Array.from(text).slice(0, 160).join(''); stageSave() }
}
function togglePinned() {
  if (draft.value) { draft.value.pinned = !draft.value.pinned; stageSave() }
}
async function select(id?: string, create = false) {
  if (closing.value || (id && draft.value?.id === id) || (!id && !create)) return
  const request = ++navigation
  navigating.value = true
  try {
    if (!await flush() || request !== navigation) return
    loadError.value = ''
    const next = id ? await memos.read(id) : { id: crypto.randomUUID(), title: '', html: '', text: '', preview: '', pinned: false }
    if (request !== navigation || disposed) return
    draft.value = next
    if (create) { query.value = ''; navigating.value = false; await nextTick(); titleInput.value?.focus() }
  } catch (error) { if (request === navigation) loadError.value = errorText(error) }
  finally { if (request === navigation) navigating.value = false }
}

async function requestClose() {
  if (closing.value) return
  closing.value = true
  ++navigation
  navigating.value = false
  try {
    if (!await flush()) return
    if (props.standalone) await getCurrentWindow().destroy()
    else emit('close')
  } catch (error) { loadError.value = errorText(error) }
  finally { closing.value = false }
}

async function action(action: 'drag' | 'resize' | 'toggleMaximize', direction?: typeof resizeEdges[number]) {
  if (!props.standalone) return
  try {
    await invoke('memo_window_action', { action, direction })
    if (action === 'toggleMaximize') maximized.value = !maximized.value
  } catch (error) { loadError.value = errorText(error) }
}

function startDrag(event: PointerEvent) {
  if (event.button === 0 && !(event.target as HTMLElement).closest('button')) void action('drag')
}

function retain(unlisten: UnlistenFn) {
  if (disposed) unlisten()
  else unlisteners.push(unlisten)
}

async function initialize() {
  ready.value = false
  loadError.value = ''
  let initial = props.initialId
  try {
    if (props.standalone) {
      const result = await invoke<MemoInit>('memo_init')
      appearance.value = result.appearance
      if (!result.appearance.enabled) { await requestClose(); return }
      result.summaries.forEach(memos.accept)
      initial = result.selectedId ?? undefined
    } else await memos.refresh()
    await select(incomingSelection ?? initial ?? memos.recent.find(memo => memo.pinned)?.id ?? memos.recent[0]?.id)
    // A newly opened library is ready even when there are no notes yet.
    ready.value = true
  } catch (error) { loadError.value = errorText(error) }
}

function beforeUnload(event: BeforeUnloadEvent) {
  if (status.value !== 'saved') { event.preventDefault(); event.returnValue = true }
}

onMounted(async () => {
  try {
    if (props.standalone) {
      retain(await getCurrentWindow().onCloseRequested(event => {
        event.preventDefault()
        void requestClose()
      }))
      retain(await listen<string | null>('memo-select', event => {
        if (!event.payload) return
        if (ready.value) void select(event.payload)
        else incomingSelection = event.payload
      }))
      retain(await listen<MemoAppearance>('memos-appearance', event => {
        appearance.value = event.payload
        if (!event.payload.enabled) void requestClose()
      }))
      retain(await getCurrentWindow().onResized(async () => {
        maximized.value = await getCurrentWindow().isMaximized().catch(() => false)
      }))
    } else window.addEventListener('beforeunload', beforeUnload)
    if (!disposed) await initialize()
  } catch (error) { loadError.value = errorText(error) }
})

watch(() => preview.settings.memoEnabled, enabled => { if (!props.standalone && !enabled) void requestClose() })
onBeforeUnmount(() => {
  disposed = true
  window.removeEventListener('beforeunload', beforeUnload)
  unlisteners.forEach(unlisten => unlisten())
})
defineExpose({ requestClose })
</script>

<template>
  <section class="memo-library product-surface" :class="{ 'memo-standalone': standalone, 'is-maximized': maximized }"
    :data-theme="standalone ? appearance.theme : preview.settings.theme"
    :style="{ '--panel-opacity': (standalone ? appearance.opacity : preview.settings.opacity) / 100 }"
    aria-label="备忘录窗口">
    <header class="memo-library-header" @pointerdown="startDrag" @dblclick.self="action('toggleMaximize')">
      <div><AppIcon name="note" :size="19" /><h1>备忘录</h1></div>
      <div>
        <button class="memo-primary" :disabled="!ready || disableEditing" @click="select(undefined, true)"><AppIcon name="plus" :size="16" />新建</button>
        <button v-if="standalone" class="icon-button" :aria-label="maximized ? '还原窗口' : '最大化窗口'" :title="maximized ? '还原窗口' : '最大化窗口'" @click="action('toggleMaximize')"><AppIcon :name="maximized ? 'restore' : 'maximize'" :size="16" /></button>
        <button class="icon-button" aria-label="关闭备忘录" title="关闭" :disabled="closing" @click="requestClose"><AppIcon name="close" :size="18" /></button>
      </div>
    </header>
    <div v-if="loadError || saveError" class="memo-library-feedback" role="alert">
      <span>{{ saveError || loadError }}</span>
      <button v-if="saveError" @click="flush">重试保存</button>
      <button v-else-if="!ready" @click="initialize">重试读取</button>
    </div>
    <div class="memo-library-body">
      <aside class="memo-library-sidebar" aria-label="备忘录列表">
        <label class="memo-search"><AppIcon name="search" :size="16" /><input v-model="query" type="search" placeholder="搜索备忘录" aria-label="搜索备忘录" /></label>
        <div class="memo-note-list">
          <section v-for="group in noteGroups" :key="group.label">
            <h2>{{ group.label }}</h2>
            <button v-for="note in group.notes" :key="note.id" class="memo-list-note" :class="{ selected: note.id === draft?.id }"
              :aria-current="note.id === draft?.id ? 'true' : undefined" @click="select(note.id)">
              <AppIcon :name="note.pinned ? 'pin' : 'note'" :size="15" />
              <span><strong>{{ memoTitle(note) }}</strong><small v-if="note.preview">{{ note.preview }}</small></span>
              <time :datetime="note.updatedAt">{{ new Intl.DateTimeFormat('zh-CN', { month: 'numeric', day: 'numeric' }).format(new Date(note.updatedAt)) }}</time>
            </button>
          </section>
          <p v-if="ready && !visible.length" class="memo-empty-list">{{ searching ? '搜索中…' : query.trim() ? '没有匹配的备忘录' : '暂无备忘录' }}</p>
        </div>
      </aside>
      <section class="memo-editor-pane" aria-label="长文编辑">
        <template v-if="draft">
          <div class="memo-edit-heading">
            <div><input ref="titleInput" v-model="draft.title" placeholder="未命名备忘录" aria-label="备忘录标题" :disabled="disableEditing" @input="stageSave" />
              <button class="icon-button" :class="{ active: draft.pinned }" :aria-label="draft.pinned ? '取消置顶备忘录' : '置顶备忘录'" :aria-pressed="draft.pinned" :disabled="disableEditing" @click="togglePinned"><AppIcon name="pin" :size="18" /></button>
            </div>
            <p role="status"><time v-if="editedDate" :datetime="saved?.updatedAt">{{ editedDate }}</time><span>{{ statusText }}</span></p>
          </div>
          <MemoEditor :key="draft.id" :html="draft.html" :disabled="disableEditing" @change="bodyChanged" />
        </template>
        <div v-else class="memo-editor-empty">
          <AppIcon name="note" :size="34" />
          <p>{{ !ready ? loadError ? '备忘录暂不可用' : '正在读取备忘录…' : '选一条备忘录，或新建一条开始记录' }}</p>
          <button v-if="ready" class="memo-primary" @click="select(undefined, true)"><AppIcon name="plus" :size="15" />新建备忘录</button>
        </div>
      </section>
    </div>
    <template v-if="standalone && !maximized">
      <span v-for="edge in resizeEdges" :key="edge" class="mail-resize-handle" :class="'resize-' + edge" aria-hidden="true" @pointerdown.stop.prevent="action('resize', edge)" />
    </template>
  </section>
</template>
