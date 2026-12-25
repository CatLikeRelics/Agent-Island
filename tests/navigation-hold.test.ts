import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { computed, effectScope, ref, type EffectScope } from 'vue'
import { createPinia, disposePinia, setActivePinia, type Pinia } from 'pinia'
import { usePreviewStore } from '../src/stores/preview'
import { useDetailInteraction, HOVER_CLOSE_DELAY } from '../src/composables/useDetailInteraction'

let pinia: Pinia, scope: EffectScope
beforeEach(() => { vi.useFakeTimers(); pinia = createPinia(); setActivePinia(pinia); scope = effectScope() })
afterEach(() => { scope.stop(); disposePinia(pinia); vi.useRealTimers() })
describe('mail navigation in hover mode', () => {
  it('keeps the mailbox open when its shorter layout moves the footer away from the stationary pointer', () => {
    const store = usePreviewStore()
    const interaction = scope.run(() => useDetailInteraction(store, ref(false), computed(() => store.navigationHoldPoint !== null)))!
    interaction.enterPanel()
    store.openMailbox({ detail: 1, screenX: 200, screenY: 500 } as MouseEvent)
    interaction.leavePanel()
    vi.advanceTimersByTime(2000)
    expect(store.detailOpen).toBe(true)
    expect(store.activeTab).toBe('mail')
    expect(store.pinned).toBe(false)
    store.navigationHoldPoint = null
    vi.advanceTimersByTime(HOVER_CLOSE_DELAY)
    expect(store.detailOpen).toBe(false)
  })
  it('still closes explicitly and never retains a stale hold after collapse', () => {
    const store = usePreviewStore()
    store.openMailbox({ detail: 1, screenX: 200, screenY: 500 } as MouseEvent)
    store.detailOpen = false
    expect(store.navigationHoldPoint).toBeNull()
    store.settings.detailTrigger = 'click'
    store.openMailbox({ detail: 1, screenX: 200, screenY: 500 } as MouseEvent)
    expect(store.navigationHoldPoint).toBeNull()
  })
})
