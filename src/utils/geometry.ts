import type { DockEdge, Point, Size } from '../types/quota'

export const PILL_SIZE: Size = { width: 200, height: 44 }
export const SIDE_PILL_SIZE: Size = { width: 76, height: 96 }

export interface LayoutMetrics {
  pill: Size
  sidePill: Size
  topPanel: Size
  sidePanel: Size
  detailWidth: number
  gap: number
  mailExtra: number
}

export const DEFAULT_METRICS: LayoutMetrics = {
  pill: PILL_SIZE, sidePill: SIDE_PILL_SIZE,
  topPanel: { width: 420, height: 204 }, sidePanel: { width: 252, height: 360 }, detailWidth: 400, gap: 12, mailExtra: 32,
}

// CSS tokens are authoritative at runtime; defaults also allow geometry tests without a DOM.
export function readLayoutMetrics(style: Pick<CSSStyleDeclaration, 'getPropertyValue'>): LayoutMetrics {
  const px = (name: string, fallback: number) => {
    const value = Number.parseFloat(style.getPropertyValue(name))
    return Number.isFinite(value) && value > 0 ? value : fallback
  }
  return {
    pill: { width: px('--pill-width', 200), height: px('--pill-height', 44) },
    sidePill: { width: px('--pill-side-width', 76), height: px('--pill-side-height', 96) },
    topPanel: { width: px('--dock-top-width', 420), height: px('--dock-top-height', 204) },
    sidePanel: { width: px('--dock-side-width', 252), height: px('--dock-side-height', 360) },
    detailWidth: px('--detail-width', 400), gap: px('--window-gap', 12),
    mailExtra: px('--mail-capsule-extra', 32),
  }
}

export function withMailNotification(metrics: LayoutMetrics, hasMail: boolean): LayoutMetrics {
  if (!hasMail) return metrics
  return { ...metrics, pill: { ...metrics.pill, width: metrics.pill.width + metrics.mailExtra }, sidePill: { ...metrics.sidePill, height: metrics.sidePill.height + metrics.mailExtra } }
}

export function pillSize(edge: DockEdge, metrics: LayoutMetrics = DEFAULT_METRICS): Size {
  return edge === 'left' || edge === 'right' ? metrics.sidePill : metrics.pill
}

export function clampPoint(point: Point, bounds: Size, size: Size): Point {
  return {
    x: Math.max(0, Math.min(point.x, Math.max(0, bounds.width - size.width))),
    y: Math.max(0, Math.min(point.y, Math.max(0, bounds.height - size.height))),
  }
}

export function dockPoint(edge: DockEdge, point: Point, bounds: Size, size: Size = pillSize(edge)): Point {
  const result = clampPoint(point, bounds, size)
  if (edge === 'left') result.x = 0
  if (edge === 'right') result.x = Math.max(0, bounds.width - size.width)
  if (edge === 'top') result.y = 0
  return result
}

export function nearestEdge(point: Point, bounds: Size, threshold = 20, size: Size = PILL_SIZE): DockEdge {
  const distances: Array<[DockEdge, number]> = [
    ['top', Math.abs(point.y)],
    ['left', Math.abs(point.x)],
    ['right', Math.abs(bounds.width - point.x - size.width)],
  ]
  distances.sort((a, b) => a[1] - b[1])
  return distances[0]![1] <= threshold ? distances[0]![0] : 'none'
}

export function expandedPanelSize(edge: DockEdge, bounds: Size, metrics: LayoutMetrics = DEFAULT_METRICS): Size {
  const size = edge === 'top' ? metrics.topPanel : metrics.sidePanel
  return { width: Math.max(1, Math.min(size.width, bounds.width - 24)), height: Math.max(1, Math.min(size.height, bounds.height - 24)) }
}

export function expandedDockPoint(edge: DockEdge, anchor: Point, bounds: Size, expanded: Size, collapsed: Size = pillSize(edge)): Point {
  return dockPoint(edge, {
    x: anchor.x + (collapsed.width - expanded.width) / 2,
    y: anchor.y + (collapsed.height - expanded.height) / 2,
  }, bounds, expanded)
}

export function detailPoint(point: Point, edge: DockEdge, bounds: Size, panel: Size, pill: Size = pillSize(edge), gap = 12): Point {
  let x = point.x + pill.width / 2 - panel.width / 2
  let y = point.y + pill.height + gap
  if (edge === 'left') { x = point.x + pill.width + gap; y = point.y }
  if (edge === 'right') { x = point.x - panel.width - gap; y = point.y }
  if (y + panel.height > bounds.height - 12 && point.y > bounds.height / 2) {
    y = point.y - panel.height - gap
  }
  return {
    x: Math.max(12, Math.min(x, Math.max(12, bounds.width - panel.width - 12))),
    y: Math.max(12, Math.min(y, Math.max(12, bounds.height - panel.height - 12))),
  }
}
