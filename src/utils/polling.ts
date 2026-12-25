/** Each task owns its own clock and skips overlapping requests. */
export function createPollingTask(refresh: () => void | Promise<void>, minSeconds = 30) {
  let timer: ReturnType<typeof setInterval> | undefined
  let busy = false
  function stop() { clearInterval(timer); timer = undefined }
  function tick() {
    if (busy) return
    busy = true
    void Promise.resolve().then(refresh).catch(() => { /* Stores report request errors. */ }).finally(() => { busy = false })
  }
  function start(seconds: number) {
    stop()
    const delay = (Number.isFinite(seconds) ? Math.min(3600, Math.max(minSeconds, seconds)) : 60) * 1000
    timer = setInterval(tick, delay)
  }
  return { start, stop }
}
