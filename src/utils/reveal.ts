/**
 * Reveals a target inside a horizontal scroller without touching the page's
 * vertical scroll position. Callers decide when this is appropriate; manual
 * scroll and keyboard focus do not call it.
 */
export function revealHorizontal(container: HTMLElement, target: HTMLElement | null, padding = 12): boolean {
  if (!target || container.scrollWidth <= container.clientWidth + 1) return false
  const view = container.getBoundingClientRect()
  const rect = target.getBoundingClientRect()
  const left = view.left + padding
  const right = view.right - padding
  const delta = rect.left < left ? rect.left - left : rect.right > right ? rect.right - right : 0
  if (delta === 0) return false
  const before = container.scrollLeft
  container.scrollLeft = before + delta
  return container.scrollLeft !== before
}
