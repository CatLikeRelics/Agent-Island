import { clampPoint, detailPoint, dockPoint, expandedDockPoint, expandedPanelSize, pillSize } from '../utils/geometry'
import type { LayoutMetrics } from '../utils/geometry'
import type { DockEdge, Point, Size } from '../types/quota'

export interface Rect extends Point, Size {}
export interface NativeLayout { frame: Rect; pill: Rect; expanded: Rect; detail: Rect; center: Point; maxDetailHeight: number }
export interface DesktopScreen { area: Rect; scale: number }
export function shouldPinCapsule(state: { enabled: boolean; detailOpen: boolean; modalOpen: boolean; transitioning: boolean }): boolean {
  return state.enabled && !state.detailOpen && !state.modalOpen && !state.transitioning
}

export function nativeLayout(screen: DesktopScreen, center: Point, edge: DockEdge, metrics: LayoutMetrics, detailHeight: number, settingsOpen: boolean, modalOpen: boolean, dragging = false, modalSize: Size = { width: 900, height: 600 }): NativeLayout {
  const { area, scale } = screen
  const bounds = { width: area.width / scale, height: area.height / scale }
  const compact = pillSize(edge, metrics)
  const pillPoint = dockPoint(edge, { x: (center.x - area.x) / scale - compact.width / 2, y: (center.y - area.y) / scale - compact.height / 2 }, bounds, compact)
  const centerPhysical = { x: area.x + (pillPoint.x + compact.width / 2) * scale, y: area.y + (pillPoint.y + compact.height / 2) * scale }
  const expandedSize = expandedPanelSize(edge, bounds, metrics)
  const expandedPoint = expandedDockPoint(edge, pillPoint, bounds, expandedSize, compact)
  const maxDetailHeight = Math.max(120, Math.min(600, bounds.height - compact.height - 2 * metrics.gap - 24))
  const detailSize = { width: Math.min(metrics.detailWidth, bounds.width - 24), height: Math.min(detailHeight, maxDetailHeight) }
  const detailAnchor = settingsOpen && edge !== 'none' ? expandedPoint : pillPoint
  const detailAnchorSize = settingsOpen && edge !== 'none' ? expandedSize : compact
  const detail = { ...detailPoint(detailAnchor, edge, bounds, detailSize, detailAnchorSize, metrics.gap), ...detailSize }
  const pill = { ...pillPoint, ...compact }, expanded = { ...expandedPoint, ...expandedSize }
  // Keep a transparent canvas around the compact capsule so expansion never moves the OS window.
  // The native controller makes all unused canvas space ignore mouse input.
  const shapes = dragging ? [pill] : edge === 'none' ? [pill, detail] : settingsOpen ? [pill, expanded, detail] : [pill, expanded]
  let x = Math.min(...shapes.map(rect => rect.x)), y = Math.min(...shapes.map(rect => rect.y))
  let width = Math.max(...shapes.map(rect => rect.x + rect.width)) - x
  let height = Math.max(...shapes.map(rect => rect.y + rect.height)) - y
  if (modalOpen) {
    width = Math.min(modalSize.width, bounds.width - 24); height = Math.min(modalSize.height, bounds.height - 24)
    const point = clampPoint({ x: (bounds.width - width) / 2, y: (bounds.height - height) / 2 }, bounds, { width, height })
    x = point.x; y = point.y
  }
  const local = (rect: Rect) => ({ ...rect, x: rect.x - x, y: rect.y - y })
  return { frame: { x: Math.round(area.x + x * scale), y: Math.round(area.y + y * scale), width, height }, pill: local(pill), expanded: local(expanded), detail: local(detail), center: centerPhysical, maxDetailHeight }
}
