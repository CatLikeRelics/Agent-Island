import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { errorText, invoke, isDesktop } from '../desktop/bridge'
import type { Theme } from '../types/quota'

export interface MemoDraft {
  id: string
  title: string
  html: string
  text: string
  preview: string
  pinned: boolean
}

export interface Memo extends MemoDraft { updatedAt: string; pinOrder?: number | null }
export type MemoSummary = Omit<Memo, 'html' | 'text'>
export interface MemoAppearance { theme: Theme; opacity: number; enabled: boolean }
export interface MemoInit { appearance: MemoAppearance; selectedId: string | null; summaries: MemoSummary[] }

const previewKey = 'agent-island-memos'
export function memoTitle(note: MemoSummary | MemoDraft) { return note.title.trim() || '未命名备忘录' }

function pinnedNotes<T extends MemoSummary>(notes: T[]) {
  return notes.filter(note => note.pinned).sort((a, b) =>
    (a.pinOrder ?? Number.MAX_SAFE_INTEGER) - (b.pinOrder ?? Number.MAX_SAFE_INTEGER)
      || b.updatedAt.localeCompare(a.updatedAt) || a.id.localeCompare(b.id))
}

function browserMemos(): Memo[] {
  const raw = localStorage.getItem(previewKey)
  const notes = raw ? JSON.parse(raw) as Memo[] : []
  pinnedNotes(notes).forEach((note, position) => { note.pinOrder = position })
  return notes
}

function summaryOf(memo: Memo): MemoSummary {
  return { id: memo.id, title: memo.title, preview: memo.preview, pinned: memo.pinned, pinOrder: memo.pinOrder, updatedAt: memo.updatedAt }
}

export const useMemoStore = defineStore('memos', () => {
  const summaries = ref<MemoSummary[]>([])
  const openError = ref('')
  const previewOpen = ref(false)
  const previewSelection = ref<string>()
  const opening = ref(false)
  const recent = computed(() => [...summaries.value].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt)))
  const pinned = computed(() => pinnedNotes(summaries.value))
  let refreshVersion = 0

  function accept(summary: MemoSummary) {
    const current = summaries.value.find(item => item.id === summary.id)
    if (current && current.updatedAt > summary.updatedAt) return
    summaries.value = current
      ? summaries.value.map(item => item.id === summary.id ? summary : item)
      : [...summaries.value, summary]
  }

  async function refresh() {
    const version = ++refreshVersion
    const latest = isDesktop ? await invoke<MemoSummary[]>('memo_summaries') : browserMemos().map(summaryOf)
    if (version === refreshVersion) summaries.value = latest
  }

  async function open(id?: string) {
    if (opening.value) return
    opening.value = true
    openError.value = ''
    try {
      if (isDesktop) await invoke('memo_open', { id: id ?? null })
      else { previewSelection.value = id; previewOpen.value = true }
    } catch (error) { openError.value = errorText(error) }
    finally { opening.value = false }
  }

  async function search(query: string) {
    if (isDesktop) return invoke<string[]>('memo_search', { query })
    const term = query.toLocaleLowerCase()
    return browserMemos().filter(note => [memoTitle(note), note.text ?? note.preview].some(value => value.toLocaleLowerCase().includes(term))).map(note => note.id)
  }

  async function read(id: string) {
    if (isDesktop) return invoke<Memo>('memo_read', { id })
    const memo = browserMemos().find(item => item.id === id)
    if (!memo) throw new Error('找不到该备忘录')
    return memo
  }

  async function save(draft: MemoDraft) {
    if (isDesktop) { accept(await invoke<MemoSummary>('memo_save', { draft })); return }
    const notes = browserMemos()
    const pinned = pinnedNotes(notes)
    const pinOrder = draft.pinned ? pinned.find(item => item.id === draft.id)?.pinOrder ?? pinned.length : null
    const memo = { ...draft, pinOrder, updatedAt: new Date().toISOString() }
    const next = [...notes.filter(item => item.id !== memo.id), memo]
    localStorage.setItem(previewKey, JSON.stringify(next))
    summaries.value = next.map(summaryOf)
  }

  async function remove(id: string) {
    if (isDesktop) await invoke('memo_delete', { id })
    else {
      const next = browserMemos().filter(note => note.id !== id)
      localStorage.setItem(previewKey, JSON.stringify(next))
    }
    ++refreshVersion
    summaries.value = summaries.value.filter(note => note.id !== id)
  }

  async function movePin(source: string, target: string, after: boolean) {
    const ids = pinned.value.map(note => note.id)
    const sourceIndex = ids.indexOf(source)
    if (source === target || sourceIndex < 0 || !ids.includes(target)) return
    ids.splice(sourceIndex, 1)
    const destination = ids.indexOf(target) + Number(after)
    if (destination === sourceIndex) return
    ids.splice(destination, 0, source)

    if (isDesktop) {
      const reordered = await invoke<MemoSummary[]>('memo_reorder', { ids })
      reordered.forEach(accept)
      return
    }
    const positions = new Map(ids.map((id, position) => [id, position]))
    const notes = browserMemos()
    const ordered = pinnedNotes(notes)
    if (ordered.length !== positions.size || ordered.some(note => !positions.has(note.id))) {
      throw new Error('置顶列表已变化，请重新排序')
    }
    ordered.forEach(note => { note.pinOrder = positions.get(note.id) })
    localStorage.setItem(previewKey, JSON.stringify(notes))
    summaries.value = notes.map(summaryOf)
  }

  return { recent, pinned, movePin, remove, opening, openError, previewOpen, previewSelection, accept, refresh, open, search, read, save }
})
