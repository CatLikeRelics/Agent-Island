import { computed, ref } from 'vue'
import { errorText, invoke, isDesktop } from '../desktop/bridge'
import type { UsageStats } from '../types/usageStats'
import { normalizeUsageStats } from '../utils/usageStats'

/**
 * Loads the native usage statistics. A failed refresh keeps the last successful
 * payload on screen and reports the failure separately.
 */
export function useUsageStats() {
  const stats = ref<UsageStats | null>(null)
  const loading = ref(false)
  const refreshError = ref('')
  const loadedAt = ref('')
  let requestId = 0

  const initialLoading = computed(() => loading.value && stats.value === null)
  const hasData = computed(() => stats.value !== null)

  async function load(): Promise<void> {
    if (loading.value) return
    const id = ++requestId
    loading.value = true
    refreshError.value = ''
    try {
      if (!isDesktop) throw new Error('模型调用统计仅在桌面应用中可用')
      const payload = await invoke<unknown>('usage_stats_read')
      if (id !== requestId) return
      stats.value = normalizeUsageStats(payload)
      loadedAt.value = new Date().toISOString()
    } catch (error) {
      if (id !== requestId) return
      refreshError.value = stats.value
        ? `刷新失败：${errorText(error)}。正在显示上次成功读取的数据。`
        : `读取模型调用统计失败：${errorText(error)}`
    } finally {
      if (id === requestId) loading.value = false
    }
  }

  return { stats, loading, refreshError, loadedAt, initialLoading, hasData, load }
}
