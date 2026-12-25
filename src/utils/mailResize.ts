import type { Point, Size } from '../types/quota'

export type MailResizeDirection = 'East' | 'North' | 'NorthEast' | 'NorthWest' | 'South' | 'SouthEast' | 'SouthWest' | 'West'
export interface MailRect extends Point, Size {}
export function resizeMailRect(rect: MailRect, direction: MailResizeDirection, delta: Point, viewport: Size): MailRect {
  const margin = 12
  const minWidth = Math.min(560, viewport.width - margin * 2), minHeight = Math.min(360, viewport.height - margin * 2)
  let left = rect.x, top = rect.y, right = rect.x + rect.width, bottom = rect.y + rect.height
  if (direction.includes('East')) right = Math.max(left + minWidth, Math.min(viewport.width - margin, right + delta.x))
  if (direction.includes('West')) left = Math.min(right - minWidth, Math.max(margin, left + delta.x))
  if (direction.includes('South')) bottom = Math.max(top + minHeight, Math.min(viewport.height - margin, bottom + delta.y))
  if (direction.includes('North')) top = Math.min(bottom - minHeight, Math.max(margin, top + delta.y))
  return { x: left, y: top, width: right - left, height: bottom - top }
}
