import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPollingTask } from '../src/utils/polling'

describe('independent quota and mail polling', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => { vi.clearAllTimers(); vi.useRealTimers() })
  it('runs each request on its own interval', async () => {
    const quota = vi.fn(), mail = vi.fn()
    createPollingTask(quota).start(30); createPollingTask(mail).start(60)
    await vi.advanceTimersByTimeAsync(30_000)
    expect(quota).toHaveBeenCalledTimes(1); expect(mail).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(30_000)
    expect(quota).toHaveBeenCalledTimes(2); expect(mail).toHaveBeenCalledTimes(1)
  })
  it('changes mail frequency without resetting the quota clock', async () => {
    const quota = vi.fn(), mail = vi.fn()
    const quotaTask = createPollingTask(quota), mailTask = createPollingTask(mail)
    quotaTask.start(60); mailTask.start(60)
    await vi.advanceTimersByTimeAsync(20_000); mailTask.start(30)
    await vi.advanceTimersByTimeAsync(30_000)
    expect(mail).toHaveBeenCalledTimes(1); expect(quota).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(10_000)
    expect(quota).toHaveBeenCalledTimes(1); expect(mail).toHaveBeenCalledTimes(1)
    quotaTask.stop()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(quota).toHaveBeenCalledTimes(1); expect(mail).toHaveBeenCalledTimes(3)
    mailTask.stop(); await vi.advanceTimersByTimeAsync(60_000)
    expect(mail).toHaveBeenCalledTimes(3)
  })
  it('does not overlap slow mail requests or block quota requests', async () => {
    let complete!: () => void
    const mail = vi.fn(() => new Promise<void>(resolve => { complete = resolve })), quota = vi.fn()
    createPollingTask(mail).start(30); createPollingTask(quota).start(30)
    await vi.advanceTimersByTimeAsync(90_000)
    expect(mail).toHaveBeenCalledTimes(1); expect(quota).toHaveBeenCalledTimes(3)
    complete(); await vi.advanceTimersByTimeAsync(30_000)
    expect(mail).toHaveBeenCalledTimes(2); expect(quota).toHaveBeenCalledTimes(4)
    complete()
  })
  it('continues polling after a failed request', async () => {
    const request = vi.fn().mockRejectedValueOnce(new Error('offline')).mockResolvedValue(undefined)
    createPollingTask(request).start(30)
    await vi.advanceTimersByTimeAsync(60_000)
    expect(request).toHaveBeenCalledTimes(2)
  })
})
