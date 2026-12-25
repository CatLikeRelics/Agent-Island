import { describe, expect, it } from 'vitest'
import { resizeMailRect, type MailResizeDirection } from '../src/utils/mailResize'
const rect = { x: 200, y: 200, width: 800, height: 600 }, viewport = { width: 1440, height: 1100 }
describe('mail reader edge resizing', () => {
  for (const direction of ['North', 'NorthEast', 'East', 'SouthEast', 'South', 'SouthWest', 'West', 'NorthWest'] as MailResizeDirection[]) {
    it(`resizes ${direction} while keeping its opposite edge fixed`, () => {
      const resized = resizeMailRect(rect, direction, { x: 30, y: 25 }, viewport)
      expect(resized.x).toBe(rect.x + (direction.includes('West') ? 30 : 0))
      expect(resized.y).toBe(rect.y + (direction.includes('North') ? 25 : 0))
      expect(resized.x + resized.width).toBe(rect.x + rect.width + (direction.includes('East') ? 30 : 0))
      expect(resized.y + resized.height).toBe(rect.y + rect.height + (direction.includes('South') ? 25 : 0))
    })
  }
  it('enforces readable minimum dimensions and viewport bounds', () => {
    expect(resizeMailRect(rect, 'SouthEast', { x: -2000, y: -2000 }, viewport)).toEqual({ ...rect, width: 560, height: 360 })
    const max = resizeMailRect(rect, 'NorthWest', { x: -2000, y: -2000 }, viewport)
    expect(max.x).toBe(12); expect(max.y).toBe(12)
  })
})
