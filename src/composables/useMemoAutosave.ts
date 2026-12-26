import { onBeforeUnmount, ref } from 'vue'
import { errorText } from '../desktop/bridge'
import type { MemoDraft } from '../stores/memos'

export function useMemoAutosave(save: (draft: MemoDraft) => Promise<void>) {
  const status = ref<'saved' | 'pending' | 'saving' | 'error'>('saved')
  const error = ref('')
  let pending: MemoDraft | undefined
  let running: Promise<boolean> | undefined
  let timer: ReturnType<typeof setTimeout> | undefined

  async function writePending() {
    while (pending) {
      const snapshot = pending
      pending = undefined
      status.value = 'saving'
      try {
        await save(snapshot)
      } catch (failure) {
        pending ??= snapshot
        status.value = 'error'
        error.value = errorText(failure)
        return false
      }
    }
    status.value = 'saved'
    error.value = ''
    return true
  }

  function flush() {
    clearTimeout(timer)
    if (!running && pending) {
      running = writePending().finally(() => { running = undefined })
    }
    return running ?? Promise.resolve(true)
  }

  function queue(draft: MemoDraft) {
    pending = { ...draft }
    if (!running) status.value = 'pending'
    clearTimeout(timer)
    timer = setTimeout(() => { void flush() }, 450)
  }

  onBeforeUnmount(() => clearTimeout(timer))
  return { status, error, queue, flush }
}
