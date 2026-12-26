import { describe, expect, it } from 'vitest'
import { nativeLayout, shouldPinCapsule } from '../src/desktop/layout'
import { DEFAULT_METRICS, withMailNotification } from '../src/utils/geometry'
import type { DockEdge } from '../src/types/quota'
import { MAIL_WINDOW_PRESETS } from '../src/utils/display'

describe('native window layers', () => {
  const compact = { enabled: true, detailOpen: false, modalOpen: false, transitioning: false }

  it('keeps the user preference for the compact capsule', () => {
    expect(shouldPinCapsule(compact)).toBe(true)
    expect(shouldPinCapsule({ ...compact, enabled: false })).toBe(false)
  })

  it('uses normal stacking throughout expansion, dialogs and exit transitions', () => {
    expect(shouldPinCapsule({ ...compact, detailOpen: true })).toBe(false)
    expect(shouldPinCapsule({ ...compact, modalOpen: true })).toBe(false)
    expect(shouldPinCapsule({ ...compact, transitioning: true })).toBe(false)
  })
})

describe('native desktop canvas', () => {
  for (const preset of MAIL_WINDOW_PRESETS) {
    it(`fits the ${preset.id} mail preset at high DPI and restores the capsule anchor`, () => {
      const screen = { area: { x: -1920, y: -100, width: 1920, height: 1040 }, scale: 1.5 }
      const original = nativeLayout(screen, { x: -960, y: -70 }, 'top', DEFAULT_METRICS, 484, false, false)
      const modal = nativeLayout(screen, original.center, 'top', DEFAULT_METRICS, 484, false, true, false, preset)
      expect(modal.frame.width).toBe(Math.min(preset.width, 1920 / 1.5 - 24))
      expect(modal.frame.height).toBe(Math.min(preset.height, 1040 / 1.5 - 24))
      expect(modal.frame.y).toBeGreaterThanOrEqual(screen.area.y)
      expect(modal.frame.y + modal.frame.height * 1.5).toBeLessThanOrEqual(screen.area.y + screen.area.height)
      expect(nativeLayout(screen, modal.center, 'top', DEFAULT_METRICS, 484, false, false)).toEqual(original)
    })
  }
  for (const scale of [1, 1.25, 1.5]) {
    for (const edge of ['none', 'top', 'left', 'right'] as DockEdge[]) {
      it(`keeps ${edge} inside a negative-origin monitor at ${scale * 100}% DPI`, () => {
        const screen = { area: { x: -1920, y: -100, width: 1920, height: 1040 }, scale }
        const result = nativeLayout(screen, { x: -960, y: 300 }, edge, DEFAULT_METRICS, 484, false, false)
        const global = (rect: typeof result.pill) => ({ x: result.frame.x + rect.x * scale, y: result.frame.y + rect.y * scale, width: rect.width * scale, height: rect.height * scale })
        for (const rect of [global(result.pill), ...(edge === 'none' ? [global(result.detail)] : [global(result.expanded)])]) {
          expect(rect.x).toBeGreaterThanOrEqual(screen.area.x - 1)
          expect(rect.y).toBeGreaterThanOrEqual(screen.area.y - 1)
          expect(rect.x + rect.width).toBeLessThanOrEqual(screen.area.x + screen.area.width + 1)
          expect(rect.y + rect.height).toBeLessThanOrEqual(screen.area.y + screen.area.height + 1)
          if (edge === 'left') expect(Math.abs(rect.x - screen.area.x)).toBeLessThan(1)
          if (edge === 'right') expect(Math.abs(rect.x + rect.width - screen.area.x - screen.area.width)).toBeLessThan(1)
          if (edge === 'top') expect(Math.abs(rect.y - screen.area.y)).toBeLessThan(1)
        }
      })
    }
  }
  it('preserves the physical capsule center when mail arrives', () => {
    const screen = { area: { x: 0, y: 0, width: 1920, height: 1040 }, scale: 1.25 }
    const center = { x: 1000, y: 90 }
    const first = nativeLayout(screen, center, 'top', DEFAULT_METRICS, 484, false, false)
    const second = nativeLayout(screen, center, 'top', withMailNotification(DEFAULT_METRICS, true), 484, false, false)
    expect(first.center).toEqual(second.center)
    expect(first.frame).toEqual(second.frame)
    expect(second.pill.width).toBe(232)
  })
  it('returns to the original anchor after a centered email dialog', () => {
    const screen = { area: { x: 1920, y: 0, width: 1920, height: 1040 }, scale: 1 }
    const center = { x: 2880, y: 22 }
    const original = nativeLayout(screen, center, 'top', DEFAULT_METRICS, 484, false, false)
    const dialog = nativeLayout(screen, center, 'top', DEFAULT_METRICS, 484, false, true)
    expect(dialog.frame.width).toBe(900); expect(dialog.frame.height).toBe(600)
    expect(nativeLayout(screen, dialog.center, 'top', DEFAULT_METRICS, 484, false, false)).toEqual(original)
  })
  it('flips floating details above a capsule near the taskbar and reserves only the capsule while dragging', () => {
    const screen = { area: { x: 0, y: 0, width: 1440, height: 860 }, scale: 1 }
    const layout = nativeLayout(screen, { x: 720, y: 830 }, 'none', DEFAULT_METRICS, 484, false, false)
    expect(layout.detail.y + layout.detail.height).toBeLessThan(layout.pill.y)
    const dragging = nativeLayout(screen, layout.center, 'none', DEFAULT_METRICS, 484, false, false, true)
    expect(dragging.frame.width).toBe(200); expect(dragging.frame.height).toBe(44)
  })
})
