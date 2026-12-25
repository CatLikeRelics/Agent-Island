import { computed, onScopeDispose, ref, watch } from 'vue'
import { defineStore } from 'pinia'
import { desktopState, errorText, invoke, mijiaPlug } from '../desktop/bridge'
import { createPollingTask } from '../utils/polling'

type PowerSample = { powerW: number; sampledAt: string; isOn?: boolean | null }
const refreshSeconds = 5

export const useMijiaPowerStore = defineStore('mijiaPower', () => {
  const sample = ref<PowerSample>()
  const loading = ref(false)
  const error = ref('')
  const diagnosing = ref(false)
  const enabled = computed(() => desktopState.ready && mijiaPlug.enabled)
  const poll = createPollingTask(refresh, refreshSeconds)
  let version = 0

  function clearReading() {
    version++
    sample.value = undefined
    error.value = ''
  }

  async function refresh() {
    if (!enabled.value || loading.value || diagnosing.value) return
    const requestVersion = version
    loading.value = true
    try {
      const update = await invoke<PowerSample>('mijia_power_read')
      if (requestVersion !== version) return
      if (!Number.isFinite(update.powerW) || !Number.isFinite(Date.parse(update.sampledAt))) {
        throw new Error('插座功率响应格式无效')
      }
      sample.value = update
      error.value = ''
    } catch (failure) {
      if (requestVersion !== version) return
      sample.value = undefined
      error.value = errorText(failure)
    } finally {
      loading.value = false
    }
  }

  watch(enabled, active => {
    if (active) poll.start(refreshSeconds)
    else poll.stop()
  }, { immediate: true, flush: 'sync' })
  watch([() => mijiaPlug.enabled, () => mijiaPlug.ip, () => mijiaPlug.tokenConfigured], clearReading, { flush: 'sync' })
  onScopeDispose(() => {
    poll.stop()
    clearReading()
  })

  return { sample, loading, error, diagnosing, refresh, clearReading }
})
