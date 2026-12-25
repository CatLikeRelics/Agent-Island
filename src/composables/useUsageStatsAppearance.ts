import { onBeforeUnmount, onMounted, ref } from 'vue'
import { errorText, invoke, isDesktop } from '../desktop/bridge'
import { defaultUsageAppearance, normalizeUsageAppearance, type UsageAppearance } from '../utils/usageAppearance'

/**
 * Appearance is lightweight: it is read on mount and when the window regains
 * focus, so theme/font changes made elsewhere arrive without polling stats.
 */
export function useUsageStatsAppearance() {
  const appearance = ref<UsageAppearance>(defaultUsageAppearance())
  const appearanceError = ref('')
  let inFlight = false

  async function refresh(): Promise<void> {
    if (!isDesktop || inFlight) return
    inFlight = true
    try {
      appearance.value = normalizeUsageAppearance(await invoke<unknown>('usage_stats_appearance'))
      appearanceError.value = ''
    } catch (error) {
      appearanceError.value = `外观同步失败：${errorText(error)}`
    } finally {
      inFlight = false
    }
  }

  function onFocus() { void refresh() }

  onMounted(() => {
    void refresh()
    window.addEventListener('focus', onFocus)
  })
  onBeforeUnmount(() => window.removeEventListener('focus', onFocus))

  return { appearance, appearanceError, refresh }
}
