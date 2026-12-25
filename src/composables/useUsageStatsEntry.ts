import { ref } from 'vue'
import { errorText, invoke, isDesktop } from '../desktop/bridge'

/**
 * Opening the statistics window is a fire-and-forget native call. On failure the
 * caller renders `entryError` next to the entry so the click never fails silently.
 */
export function useUsageStatsEntry() {
  const opening = ref(false)
  const entryError = ref('')

  async function open(): Promise<boolean> {
    if (opening.value) return false
    entryError.value = ''
    if (!isDesktop) {
      entryError.value = '模型调用统计仅在桌面应用中可用'
      return false
    }
    opening.value = true
    try {
      await invoke('usage_stats_open')
      return true
    } catch (error) {
      entryError.value = `无法打开模型调用统计：${errorText(error)}`
      return false
    } finally {
      opening.value = false
    }
  }

  return { opening, entryError, open }
}
