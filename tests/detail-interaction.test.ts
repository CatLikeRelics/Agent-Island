import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, reactive, ref, type EffectScope } from 'vue'
import { HOVER_CLOSE_DELAY, HOVER_OPEN_DELAY, useDetailInteraction } from '../src/composables/useDetailInteraction'
import type { DetailTrigger, PreviewSettings } from '../src/types/quota'
import { defaultDisplaySettings } from '../src/utils/display'

let scope: EffectScope

function setup(trigger: DetailTrigger = 'hover') {
  scope = effectScope()
  const state = reactive({
    detailOpen: false,
    pinned: false,
    settings: { theme: 'glass', detailTrigger: trigger, autoCollapse: true, alwaysOnTop: true, autostart: false, hideInFullscreen: true, opacity: 94, refreshSeconds: 60, mailRefreshSeconds: 60, display: defaultDisplaySettings() } satisfies PreviewSettings,
  })
  const pointerActive = ref(false)
  const protectedInteraction = ref(false)
  const interaction = scope.run(() => useDetailInteraction(state, pointerActive, protectedInteraction))!
  return { state, pointerActive, protectedInteraction, interaction }
}

beforeEach(() => vi.useFakeTimers())
afterEach(() => { scope?.stop(); vi.useRealTimers() })

describe('detail opening modes', () => {
  it('keeps settings or keyboard interactions open until protection ends', () => {
    const { state, protectedInteraction, interaction } = setup()
    state.detailOpen = true
    interaction.enterPill()
    interaction.leavePill()
    protectedInteraction.value = true
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(true)
    protectedInteraction.value = false
    vi.advanceTimersByTime(HOVER_CLOSE_DELAY)
    expect(state.detailOpen).toBe(false)
  })

  it('opens after hovering and ignores a brief pass over the pill', () => {
    const { state, interaction } = setup()
    interaction.enterPill()
    vi.advanceTimersByTime(HOVER_OPEN_DELAY - 1)
    expect(state.detailOpen).toBe(false)
    interaction.leavePill()
    vi.advanceTimersByTime(HOVER_CLOSE_DELAY)
    expect(state.detailOpen).toBe(false)
    interaction.enterPill()
    vi.advanceTimersByTime(HOVER_OPEN_DELAY)
    expect(state.detailOpen).toBe(true)
  })

  it('keeps the panel open while crossing the gap and using its controls', () => {
    const { state, interaction } = setup()
    state.detailOpen = true
    interaction.enterPill()
    interaction.leavePill()
    vi.advanceTimersByTime(HOVER_CLOSE_DELAY - 50)
    interaction.enterPanel()
    vi.advanceTimersByTime(HOVER_CLOSE_DELAY * 2)
    expect(state.detailOpen).toBe(true)
    interaction.leavePanel()
    vi.advanceTimersByTime(HOVER_CLOSE_DELAY)
    expect(state.detailOpen).toBe(false)
  })

  it('does not open on hover in click mode and toggles on clicks', () => {
    const { state, interaction } = setup('click')
    interaction.enterPill()
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(false)
    interaction.activate('pointer')
    expect(state.detailOpen).toBe(true)
    interaction.leavePill()
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(true)
    interaction.activate('pointer')
    expect(state.detailOpen).toBe(false)
  })

  it('a click in hover mode keeps an already open panel open', () => {
    const { state, interaction } = setup()
    state.detailOpen = true
    interaction.activate('pointer')
    expect(state.detailOpen).toBe(true)
  })

  it('allows keyboard and touch toggling in hover mode', () => {
    const { state, interaction } = setup()
    interaction.activate('keyboard')
    expect(state.detailOpen).toBe(true)
    interaction.activate('keyboard')
    expect(state.detailOpen).toBe(false)
    interaction.activate('pointer', 'touch')
    expect(state.detailOpen).toBe(true)
    interaction.activate('pointer', 'touch')
    expect(state.detailOpen).toBe(false)
  })

  it('cancels a pending open when the mode changes', () => {
    const { state, interaction } = setup()
    interaction.enterPill()
    state.settings.detailTrigger = 'click'
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(false)
  })

  it('cancels pending hover actions as soon as a pointer drag starts', () => {
    const { state, pointerActive, interaction } = setup()
    interaction.enterPill()
    vi.advanceTimersByTime(80)
    pointerActive.value = true
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(false)
    interaction.enterPill()
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(false)
  })

  it('keeps pinned details open and closes after unpinning outside', () => {
    const { state, interaction } = setup()
    state.detailOpen = true
    interaction.enterPill()
    interaction.leavePill()
    state.pinned = true
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(true)
    state.pinned = false
    vi.advanceTimersByTime(HOVER_CLOSE_DELAY)
    expect(state.detailOpen).toBe(false)
  })

  it('respects the automatic collapse setting', () => {
    const { state, interaction } = setup()
    state.detailOpen = true
    state.settings.autoCollapse = false
    interaction.enterPanel()
    interaction.leavePanel()
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(true)
  })

  it('closing explicitly cancels a pending hover open', () => {
    const { state, interaction } = setup()
    interaction.enterPill()
    interaction.close()
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(false)
  })

  it('cleans up timers when the preview is unmounted', () => {
    const { state, interaction } = setup()
    interaction.enterPill()
    scope.stop()
    vi.advanceTimersByTime(1000)
    expect(state.detailOpen).toBe(false)
  })
})
