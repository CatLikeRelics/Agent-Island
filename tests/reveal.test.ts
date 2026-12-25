import { describe, expect, it } from 'vitest'
import { revealHorizontal } from '../src/utils/reveal'

function container(viewLeft: number, viewRight: number, scrollWidth: number, scrollLeft = 50) {
  return {
    scrollWidth, clientWidth: viewRight - viewLeft, scrollLeft,
    getBoundingClientRect: () => ({ left: viewLeft, right: viewRight }) as DOMRect,
  } as unknown as HTMLElement
}

function target(left: number, right: number) {
  return { getBoundingClientRect: () => ({ left, right }) as DOMRect } as unknown as HTMLElement
}

describe('horizontal reveal', () => {
  it('scrolls a right-side target into view with padding', () => {
    const scroller = container(100, 500, 800)
    expect(revealHorizontal(scroller, target(600, 620))).toBe(true)
    expect(scroller.scrollLeft).toBe(182)
  })

  it('scrolls a left-side target back into view', () => {
    const scroller = container(100, 500, 800)
    expect(revealHorizontal(scroller, target(90, 110))).toBe(true)
    expect(scroller.scrollLeft).toBe(28)
  })

  it('leaves fitting content, already visible targets and missing targets alone', () => {
    const fits = container(100, 500, 400)
    expect(revealHorizontal(fits, target(600, 620))).toBe(false)
    expect(fits.scrollLeft).toBe(50)

    const visible = container(100, 500, 800)
    expect(revealHorizontal(visible, target(300, 400))).toBe(false)
    expect(visible.scrollLeft).toBe(50)

    const missing = container(100, 500, 800)
    expect(revealHorizontal(missing, null)).toBe(false)
    expect(missing.scrollLeft).toBe(50)
  })
})
