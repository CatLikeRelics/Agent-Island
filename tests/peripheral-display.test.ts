import { afterEach, describe, expect, it, vi } from 'vitest'
import { usePeripheralDisplay } from '../src/composables/usePeripheralDisplay'
import type { PeripheralDisplay } from '../src/types/peripherals'

const initial: PeripheralDisplay = { enabled: true, monitorId: 'monitor-1', gap: 8, style: 'ring', color: '#3A9960' }
const load = (persist = vi.fn(async (value: PeripheralDisplay) => value)) => {
  const settings = usePeripheralDisplay(persist)
  settings.hydrate(initial, settings.revision())
  return { ...settings, persist }
}

afterEach(() => vi.useRealTimers())

describe('taskbar settings autosave', () => {
  it('serializes rapid changes without restoring an outdated response', async () => {
    let finishFirst!: (value: PeripheralDisplay) => void
    const persist = vi.fn(async (value: PeripheralDisplay) => value)
      .mockImplementationOnce(() => new Promise(resolve => { finishFirst = resolve }))
    const settings = load(persist)
    const oldPoll = settings.revision()

    settings.update({ enabled: false })
    await Promise.resolve()
    expect(persist).toHaveBeenCalledOnce()

    settings.update({ style: 'segmented' })
    settings.update({ monitorId: 'monitor-2' })
    const saved = settings.flush()
    finishFirst({ ...initial, enabled: false })
    expect(await saved).toBe(true)
    settings.hydrate(initial, oldPoll)

    const expected = { ...initial, enabled: false, style: 'segmented', monitorId: 'monitor-2' }
    expect(persist).toHaveBeenCalledTimes(2)
    expect(persist).toHaveBeenLastCalledWith(expected)
    expect(settings.display.value).toEqual(expected)
    expect(settings.dirty.value).toBe(false)
  })

  it('updates the preview while dragging and saves the last value after a pause', async () => {
    vi.useFakeTimers()
    const settings = load()
    settings.update({ gap: 11 }, true)
    await vi.advanceTimersByTimeAsync(100)
    settings.update({ gap: 15 }, true)
    expect(settings.display.value.gap).toBe(15)
    await vi.advanceTimersByTimeAsync(249)
    expect(settings.persist).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1)
    expect(settings.persist).toHaveBeenCalledExactlyOnceWith({ ...initial, gap: 15 })
  })

  it('flushes a pending slider change without waiting for the debounce', async () => {
    vi.useFakeTimers()
    const settings = load()
    settings.update({ gap: 19 }, true)
    expect(await settings.flush()).toBe(true)
    await vi.advanceTimersByTimeAsync(300)
    expect(settings.persist).toHaveBeenCalledExactlyOnceWith({ ...initial, gap: 19 })
  })

  it('returns a failed change to the last saved value and reports the error', async () => {
    const settings = load()
    settings.persist.mockRejectedValueOnce('无法写入设置')
    settings.update({ style: 'percentage' })
    expect(await settings.flush()).toBe(false)
    expect(settings.display.value).toEqual(initial)
    expect(settings.error.value).toContain('无法写入设置')
    settings.update({ style: 'segmented' })
    expect(await settings.flush()).toBe(true)
    expect(settings.error.value).toBe('')
  })
})
