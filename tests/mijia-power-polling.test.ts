import { createPinia, disposePinia, setActivePinia, type Pinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { desktopState, invoke, mijiaPlug } from '../src/desktop/bridge'
import { useMijiaPowerStore } from '../src/stores/mijiaPower'

vi.mock('../src/desktop/bridge', async (importOriginal) => ({
  ...await importOriginal<typeof import('../src/desktop/bridge')>(),
  invoke: vi.fn(),
}))

const reading = { powerW: 46, sampledAt: '2026-12-11T17:02:09.133Z' }

describe('application-level plug polling', () => {
  let pinia: Pinia
  beforeEach(() => {
    vi.useFakeTimers()
    pinia = createPinia()
    setActivePinia(pinia)
    desktopState.ready = true
    mijiaPlug.enabled = true
    vi.mocked(invoke).mockResolvedValue(reading)
  })
  afterEach(() => {
    disposePinia(pinia)
    desktopState.ready = false
    mijiaPlug.enabled = false
    vi.mocked(invoke).mockReset()
    vi.useRealTimers()
  })

  it('shares the reading and the five-second timer across consumers', async () => {
    const store = useMijiaPowerStore()
    await vi.advanceTimersByTimeAsync(4_999)
    expect(invoke).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1)
    expect(store.sample).toEqual(reading)

    await vi.advanceTimersByTimeAsync(1_000)
    expect(useMijiaPowerStore().sample).toEqual(reading)
    expect(invoke).toHaveBeenCalledTimes(1)
    await vi.advanceTimersByTimeAsync(4_000)
    expect(invoke).toHaveBeenCalledTimes(2)
  })

  it('skips busy ticks and discards an in-flight reading when disabled', async () => {
    let finish!: (data: typeof reading) => void
    vi.mocked(invoke).mockReturnValueOnce(new Promise(resolve => { finish = resolve }))
    const store = useMijiaPowerStore()
    store.diagnosing = true
    await vi.advanceTimersByTimeAsync(5_000)
    expect(invoke).not.toHaveBeenCalled()

    store.diagnosing = false
    await vi.advanceTimersByTimeAsync(10_000)
    expect(invoke).toHaveBeenCalledTimes(1)
    mijiaPlug.enabled = false
    finish(reading)
    await vi.advanceTimersByTimeAsync(5_000)
    expect(store.sample).toBeUndefined()
    expect(invoke).toHaveBeenCalledTimes(1)
  })
})
