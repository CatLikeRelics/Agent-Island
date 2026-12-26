<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { errorText, invoke } from '../desktop/bridge'
import { memoTitle, useMemoStore, type MemoAppearance, type MemoDraft, type MemoInit, type MemoSummary } from '../stores/memos'
import { useMemoAutosave } from '../composables/useMemoAutosave'
import { useMemoPinDrag } from '../composables/useMemoPinDrag'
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
const library = ref<HTMLElement>()
const list = ref<HTMLElement>()
const menuElement = ref<HTMLElement>()
const noteMenu = ref<{ note: MemoSummary; x: number; y: number }>()
const confirmDialog = ref<HTMLDialogElement>()
const deleteTarget = ref<MemoSummary>()
const deleteError = ref('')
const deleting = ref(false)
let menuAnchor: HTMLElement | null = null
const { status, error: saveError, queue, flush } = useMemoAutosave(memos.save)
const disableEditing = computed(() => navigating.value || closing.value || deleting.value)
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
const visiblePins = computed(() => memos.pinned.filter(note => !query.value.trim() || matches.value?.has(note.id)))
const noteGroups = computed(() => [
  { label: '置顶', notes: visiblePins.value },
  { label: '最近', notes: visible.value.filter(note => !note.pinned) },
].filter(group => group.notes.length))
const reordering = ref(false)
const { draggedPin, dropTarget, begin: startPinDrag, move: movePinDrag, finish: finishPinDrag, cancel: cancelPinDrag, clear: clearPinDrag } =
  useMemoPinDrag(list, () => reordering.value || disableEditing.value || !!deleteTarget.value, movePin)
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
async function movePin(source: string, target: string, after: boolean) {
  if (reordering.value || disableEditing.value || deleteTarget.value) return
  reordering.value = true
  loadError.value = ''
  try {
    if (await flush()) await memos.movePin(source, target, after)
  } catch (error) { loadError.value = errorText(error) }
  finally { reordering.value = false }
}

async function openNoteMenu(event: MouseEvent | KeyboardEvent, note: MemoSummary) {
  if (disableEditing.value || deleteTarget.value || !library.value) return
  clearPinDrag()
  const anchor = event.currentTarget as HTMLElement
  menuAnchor = anchor.matches('button') ? anchor : anchor.querySelector('.memo-list-note')
  const bounds = library.value.getBoundingClientRect()
  const row = anchor.getBoundingClientRect()
  const mouse = 'clientX' in event && (event.clientX !== 0 || event.clientY !== 0)
  const x = (mouse ? event.clientX : row.left + 8) - bounds.left
  const y = (mouse ? event.clientY : row.bottom) - bounds.top
  noteMenu.value = { note, x, y }
  await nextTick()
  if (noteMenu.value?.note.id !== note.id || !menuElement.value) return
  noteMenu.value.x = Math.max(4, Math.min(x, bounds.width - menuElement.value.offsetWidth - 4))
  noteMenu.value.y = Math.max(4, Math.min(y, bounds.height - menuElement.value.offsetHeight - 4))
  menuElement.value.querySelector('button')?.focus({ preventScroll: true })
}
function dismissNoteMenu(restoreFocus = false) {
  noteMenu.value = undefined
  if (restoreFocus) menuAnchor?.focus()
}
function closeOutsideMenu(event: PointerEvent) {
  if (noteMenu.value && !menuElement.value?.contains(event.target as Node)) dismissNoteMenu()
}
function openDeleteDialog() {
  if (!noteMenu.value || !confirmDialog.value || disableEditing.value) return
  deleteTarget.value = noteMenu.value.note
  deleteError.value = ''
  dismissNoteMenu()
  confirmDialog.value.showModal()
}
function closeDeleteDialog(restoreFocus = true) {
  confirmDialog.value?.close()
  deleteTarget.value = undefined
  if (restoreFocus) menuAnchor?.focus()
  menuAnchor = null
}
function cancelDelete() {
  if (!deleting.value) closeDeleteDialog()
}
async function confirmDelete() {
  const target = deleteTarget.value
  if (!target || deleting.value) return
  deleting.value = true
  deleteError.value = ''
  let removedCurrent = false
  try {
    if (!await flush()) { deleteError.value = saveError.value; return }
    await memos.remove(target.id)
    removedCurrent = draft.value?.id === target.id
    if (removedCurrent) draft.value = undefined
    closeDeleteDialog(false)
  } catch (error) { deleteError.value = errorText(error) }
  finally { deleting.value = false }

  if (props.standalone ? !appearance.value.enabled : !preview.settings.memoEnabled) await requestClose()
  else {
    if (removedCurrent) await select(visiblePins.value[0]?.id ?? visible.value[0]?.id)
    await nextTick()
    library.value?.querySelector<HTMLElement>('.memo-list-note[aria-current="true"]')?.focus({ preventScroll: true })
  }
}
function nudgePin(id: string, direction: -1 | 1) {
  const current = visiblePins.value.findIndex(note => note.id === id)
  const target = visiblePins.value[current + direction]
  if (current >= 0 && target) void movePin(id, target.id, direction === 1)
}

async function select(id?: string, create = false) {
  if (closing.value || deleting.value || (id && draft.value?.id === id) || (!id && !create)) return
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
  if (closing.value || deleting.value) return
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
    await select(incomingSelection ?? initial ?? memos.pinned[0]?.id ?? memos.recent[0]?.id)
    // A newly opened library is ready even when there are no notes yet.
    ready.value = true
  } catch (error) { loadError.value = errorText(error) }
}

function beforeUnload(event: BeforeUnloadEvent) {
  if (status.value !== 'saved') { event.preventDefault(); event.returnValue = true }
}

onMounted(async () => {
  document.addEventListener('pointerdown', closeOutsideMenu, true)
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
  document.removeEventListener('pointerdown', closeOutsideMenu, true)
  window.removeEventListener('beforeunload', beforeUnload)
  unlisteners.forEach(unlisten => unlisten())
})
defineExpose({ requestClose })
</script>

<template>
  <section ref="library" class="memo-library product-surface" :class="{ 'memo-standalone': standalone, 'is-maximized': maximized }"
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
        <div ref="list" class="memo-note-list" @scroll="dismissNoteMenu()">
          <section v-for="group in noteGroups" :key="group.label">
            <h2>{{ group.label }}</h2>
            <div v-for="note in group.notes" :key="note.id" class="memo-note-row" :data-pin-id="note.pinned ? note.id : undefined"
              :class="{ 'has-pin-grip': note.pinned && memos.pinned.length > 1, 'pin-dragging': draggedPin === note.id,
                'drop-before': dropTarget?.id === note.id && !dropTarget.after, 'drop-after': dropTarget?.id === note.id && dropTarget.after }"
              @contextmenu.prevent.stop="openNoteMenu($event, note)">
              <button class="memo-list-note" :class="{ selected: note.id === draft?.id }"
                :aria-current="note.id === draft?.id ? 'true' : undefined" aria-haspopup="menu"
                @click="select(note.id)" @keydown.shift.f10.prevent="openNoteMenu($event, note)" @keydown.context-menu.prevent="openNoteMenu($event, note)">
                <AppIcon :name="note.pinned ? 'pin' : 'note'" :size="15" />
                <span><strong>{{ memoTitle(note) }}</strong><small v-if="note.preview">{{ note.preview }}</small></span>
                <time :datetime="note.updatedAt">{{ new Intl.DateTimeFormat('zh-CN', { month: 'numeric', day: 'numeric' }).format(new Date(note.updatedAt)) }}</time>
              </button>
              <button v-if="note.pinned && memos.pinned.length > 1" type="button" class="memo-pin-grip icon-button"
                :aria-label="'拖动排序：' + memoTitle(note)" title="拖动排序，也可按 Alt 加上下方向键"
                :disabled="reordering || deleting" @pointerdown="startPinDrag($event, note.id)" @pointermove="movePinDrag"
                @pointerup="finishPinDrag" @pointercancel="cancelPinDrag" @lostpointercapture="cancelPinDrag"
                @keydown.alt.up.prevent="nudgePin(note.id, -1)" @keydown.alt.down.prevent="nudgePin(note.id, 1)">
                <AppIcon name="grip" :size="16" />
              </button>
            </div>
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
    <div v-if="noteMenu" ref="menuElement" class="memo-note-menu" role="menu" aria-label="备忘录操作"
      :style="{ left: noteMenu.x + 'px', top: noteMenu.y + 'px' }" @keydown.esc.stop.prevent="dismissNoteMenu(true)">
      <button type="button" role="menuitem" @click="openDeleteDialog"><AppIcon name="trash" :size="16" />删除备忘录</button>
    </div>

    <dialog ref="confirmDialog" class="memo-delete-dialog product-surface" aria-labelledby="memo-delete-title"
      aria-describedby="memo-delete-description" @cancel.prevent="cancelDelete">
      <form @submit.prevent="confirmDelete">
        <h2 id="memo-delete-title">删除备忘录</h2>
        <p id="memo-delete-description">确定删除「{{ deleteTarget ? memoTitle(deleteTarget) : '' }}」吗？此操作无法撤销。</p>
        <p v-if="deleteError" class="memo-delete-error" role="alert">{{ deleteError }}</p>
        <div class="memo-delete-actions">
          <button type="button" class="memo-delete-cancel" :disabled="deleting" autofocus @click="cancelDelete">取消</button>
          <button type="submit" class="memo-delete-confirm" :disabled="deleting">{{ deleting ? '正在删除…' : '删除' }}</button>
        </div>
      </form>
    </dialog>

    <template v-if="standalone && !maximized">
      <span v-for="edge in resizeEdges" :key="edge" class="mail-resize-handle" :class="'resize-' + edge" aria-hidden="true" @pointerdown.stop.prevent="action('resize', edge)" />
    </template>
  </section>
</template>
