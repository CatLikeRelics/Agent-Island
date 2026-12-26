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

export interface Memo extends MemoDraft { updatedAt: string }
export type MemoSummary = Omit<Memo, 'html' | 'text'>
export interface MemoAppearance { theme: Theme; opacity: number; enabled: boolean }
export interface MemoInit { appearance: MemoAppearance; selectedId: string | null; summaries: MemoSummary[] }

const previewKey = 'agent-island-memos'
export function memoTitle(note: MemoSummary | MemoDraft) { return note.title.trim() || '未命名备忘录' }

function browserMemos(): Memo[] {
  const raw = localStorage.getItem(previewKey)
  return raw ? JSON.parse(raw) as Memo[] : []
}

function summaryOf(memo: Memo): MemoSummary {
  return { id: memo.id, title: memo.title, preview: memo.preview, pinned: memo.pinned, updatedAt: memo.updatedAt }
}

export const useMemoStore = defineStore('memos', () => {
  const summaries = ref<MemoSummary[]>([])
  const openError = ref('')
  const previewOpen = ref(false)
  const previewSelection = ref<string>()
  const opening = ref(false)
  const recent = computed(() => [...summaries.value].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt)))

  function accept(summary: MemoSummary) {
    const current = summaries.value.find(item => item.id === summary.id)
    if (current && current.updatedAt > summary.updatedAt) return
    summaries.value = current
      ? summaries.value.map(item => item.id === summary.id ? summary : item)
      : [...summaries.value, summary]
  }

  async function refresh() {
    const latest = isDesktop ? await invoke<MemoSummary[]>('memo_summaries') : browserMemos().map(summaryOf)
    latest.forEach(accept)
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
    const memo = { ...draft, updatedAt: new Date().toISOString() }
    const next = browserMemos().filter(item => item.id !== memo.id)
    localStorage.setItem(previewKey, JSON.stringify([...next, memo]))
    accept(summaryOf(memo))
  }

  return { recent, opening, openError, previewOpen, previewSelection, accept, refresh, open, search, read, save }
})
