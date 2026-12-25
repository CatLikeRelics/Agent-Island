import { computed, ref } from 'vue'
import { errorText } from '../desktop/bridge'
import type { PeripheralDisplay } from '../types/peripherals'

const initial: PeripheralDisplay = { enabled: false, monitorId: null, gap: 8, style: 'ring', color: '#3A9960' }
const sameDisplay = (a: PeripheralDisplay, b: PeripheralDisplay) =>
  a.enabled === b.enabled && a.monitorId === b.monitorId && a.gap === b.gap && a.style === b.style && a.color === b.color

export function usePeripheralDisplay(persist: (value: PeripheralDisplay) => Promise<PeripheralDisplay>) {
  const saved = ref({ ...initial })
  const display = ref({ ...initial })
  const saving = ref(false)
  const error = ref('')
  const dirty = computed(() => !sameDisplay(display.value, saved.value))
  let revision = 0
  let timer: ReturnType<typeof setTimeout> | undefined
  let pending: Promise<boolean> | undefined
  let requested = false

  function clearTimer() {
    clearTimeout(timer)
    timer = undefined
  }

  function hydrate(value: PeripheralDisplay, requestRevision: number) {
    if (requestRevision !== revision || dirty.value || saving.value) return
    saved.value = { ...value }
    display.value = { ...value }
  }

  function update(patch: Partial<PeripheralDisplay>, debounce = false) {
    const next = { ...display.value, ...patch }
    if (sameDisplay(next, display.value)) return
    display.value = next
    revision++
    error.value = ''
    clearTimer()
    if (debounce) timer = setTimeout(() => { void flush() }, 250)
    else void flush()
  }

  async function writePending() {
    let ok = true
    try {
      while (requested) {
        requested = false
        if (!dirty.value) continue
        const draft = display.value
        try {
          const result = await persist({ ...draft })
          saved.value = result
          if (display.value === draft) display.value = { ...result }
          ok = true
        } catch (failure) {
          error.value = '任务栏设置保存失败。' + errorText(failure)
          if (display.value === draft) display.value = { ...saved.value }
          ok = false
        } finally {
          // Ignore state polls that overlapped a write, even if it has finished by now.
          revision++
        }
      }
      return ok
    } finally {
      pending = undefined
      saving.value = false
    }
  }

  function flush(): Promise<boolean> {
    clearTimer()
    if (!dirty.value && !pending) return Promise.resolve(true)
    requested = true
    if (!pending) {
      saving.value = true
      pending = Promise.resolve().then(writePending)
    }
    return pending
  }

  return { display, saved, error, dirty, saving, update, flush, hydrate, clearTimer, revision: () => revision }
}
