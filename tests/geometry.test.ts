import { describe, expect, it } from 'vitest'
import { dockPoint, expandedDockPoint, expandedPanelSize, nearestEdge, pillSize, readLayoutMetrics } from '../src/utils/geometry'

const bounds = { width: 850, height: 640 }

describe('top and side docking', () => {
  it('does not snap to the bottom edge', () => {
    expect(nearestEdge({ x: 325, y: 596 }, bounds)).toBe('none')
    expect(nearestEdge({ x: 325, y: 585 }, bounds)).toBe('none')
  })

  it('still snaps to the top, left and right edges', () => {
    expect(nearestEdge({ x: 325, y: 12 }, bounds)).toBe('top')
    expect(nearestEdge({ x: 10, y: 300 }, bounds)).toBe('left')
    expect(nearestEdge({ x: 645, y: 300 }, bounds)).toBe('right')
  })

  it('allows side docking near the bottom corners', () => {
    expect(nearestEdge({ x: 0, y: 596 }, bounds)).toBe('left')
    expect(nearestEdge({ x: 650, y: 596 }, bounds)).toBe('right')
  })

  it('uses the narrow reference dimensions and clamps the entire side pill into view', () => {
    expect(pillSize('right')).toEqual({ width: 76, height: 96 })
    expect(dockPoint('right', { x: 650, y: 596 }, bounds)).toEqual({ x: 774, y: 544 })
    expect(dockPoint('left', { x: 50, y: 596 }, bounds)).toEqual({ x: 0, y: 544 })
  })

  it('keeps the original horizontal layout for the top edge', () => {
    expect(pillSize('top')).toEqual({ width: 200, height: 44 })
    expect(dockPoint('top', { x: 325, y: 20 }, bounds)).toEqual({ x: 325, y: 0 })
  })
})

describe('expanded panel geometry', () => {
  it('expands around the capsule center and remains flush with each dock edge', () => {
    expect(expandedDockPoint('top', { x: 325, y: 0 }, bounds, { width: 480, height: 204 })).toEqual({ x: 185, y: 0 })
    expect(expandedDockPoint('left', { x: 0, y: 300 }, bounds, { width: 252, height: 360 })).toEqual({ x: 0, y: 168 })
    expect(expandedDockPoint('right', { x: 774, y: 300 }, bounds, { width: 252, height: 360 })).toEqual({ x: 598, y: 168 })
  })

  it('clamps expanded panels at corners without changing the compact anchor', () => {
    const anchor = { x: 774, y: 544 }
    for (let i = 0; i < 5; i++) {
      expect(expandedDockPoint('right', anchor, bounds, { width: 252, height: 360 })).toEqual({ x: 598, y: 280 })
    }
    expect(anchor).toEqual({ x: 774, y: 544 })
  })

  it('reduces dimensions for narrow or short work areas', () => {
    expect(expandedPanelSize('top', { width: 350, height: 640 })).toEqual({ width: 326, height: 204 })
    expect(expandedPanelSize('right', { width: 350, height: 300 })).toEqual({ width: 252, height: 276 })
  })

  it('uses the same CSS dimensions for expanded and collapsed positioning', () => {
    const tokens: Record<string, string> = { '--pill-side-width': '82px', '--dock-side-width': '280px', '--dock-top-width': '520px', '--window-gap': '16px' }
    const metrics = readLayoutMetrics({ getPropertyValue: name => tokens[name] ?? '' })
    expect(pillSize('right', metrics).width).toBe(82)
    expect(expandedPanelSize('top', bounds, metrics).width).toBe(520)
    expect(expandedDockPoint('right', { x: 768, y: 300 }, bounds, metrics.sidePanel, metrics.sidePill).x).toBe(570)
    expect(metrics.gap).toBe(16)
  })
})
