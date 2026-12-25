import { ref } from 'vue'
import { errorText, invoke, isDesktop } from '../desktop/bridge'

export type UsageWindowAction = 'drag' | 'resize' | 'close' | 'minimize' | 'toggleMaximize'
export type UsageWindowDirection = 'north' | 'south' | 'east' | 'west' | 'northEast' | 'northWest' | 'southEast' | 'southWest'

/**
 * The statistics window owns a custom titlebar, so every window operation goes
 * through the native command. It never touches the floating island's window.
 */
export function useUsageStatsWindow() {
  const actionError = ref('')

  async function perform(action: UsageWindowAction, direction?: UsageWindowDirection): Promise<boolean> {
    if (!isDesktop) return false
    try {
      await invoke('usage_stats_window_action', direction ? { action, direction } : { action })
      actionError.value = ''
      return true
    } catch (error) {
      actionError.value = `窗口操作失败：${errorText(error)}`
      return false
    }
  }

  return { actionError, perform }
}
