import { computed, onScopeDispose, ref, watch, type Ref } from 'vue'
import type { DockEdge, Point, Size } from '../types/quota'

type DockRect = Point & Size
interface Options {
  host: Ref<HTMLElement | undefined>
  stage: Ref<HTMLElement | undefined>
  expanded: Readonly<Ref<boolean>>
  edge: Readonly<Ref<DockEdge>>
  disabled: Readonly<Ref<boolean>>
  compactRect: Readonly<Ref<DockRect>>
  expandedRect: Readonly<Ref<DockRect>>
}
interface Snapshot {
  left: number
  top: number
  width: number
  height: number
  radius: string
  contentOpacity: number
  fromPanel: boolean
}
interface RunningMotion { surface: Animation; content?: Animation; complete: () => void }

function cornerRadius(style: CSSStyleDeclaration): string {
  return [style.borderTopLeftRadius, style.borderTopRightRadius, style.borderBottomRightRadius, style.borderBottomLeftRadius].join(' ')
}

function targetRadius(style: CSSStyleDeclaration, edge: DockEdge, expanded: boolean): string {
  const radius = style.getPropertyValue(expanded ? '--panel-radius' : edge === 'top' ? '--pill-radius' : '--pill-side-radius').trim() || '20px'
  if (edge === 'top') return '0px 0px ' + radius + ' ' + radius
  if (edge === 'left') return '0px ' + radius + ' ' + radius + ' 0px'
  return radius + ' 0px 0px ' + radius
}

function durationMs(value: string, fallback: number): number {
  const parsed = Number.parseFloat(value)
  if (!Number.isFinite(parsed)) return fallback
  return Math.max(0, value.trim().endsWith('ms') ? parsed : parsed * 1000)
}

/** Morph the surface, while keeping the inner layout at its final size to avoid text reflow. */
export function useDockExpansion(options: Options) {
  const activeCount = ref(0)
  const running = new Map<HTMLElement, RunningMotion>()
  const media = window.matchMedia('(prefers-reduced-motion: reduce)')
  let snapshot: Snapshot | undefined
  let skipNext = false

  function takeSnapshot(): Snapshot | undefined {
    const panels = options.host.value?.querySelectorAll<HTMLElement>('.docked-quota-panel')
    const element = panels?.length ? panels[panels.length - 1] : options.host.value?.querySelector<HTMLElement>('.floating-pill')
    if (!element) return undefined
    const box = element.getBoundingClientRect()
    if (!box.width || !box.height) return undefined
    const content = element.querySelector<HTMLElement>('.dock-panel-layout')
    return {
      left: box.left, top: box.top, width: box.width, height: box.height,
      radius: cornerRadius(getComputedStyle(element)),
      contentOpacity: content ? Number.parseFloat(getComputedStyle(content).opacity) : 0,
      fromPanel: Boolean(content),
    }
  }

  function finish() {
    for (const motion of [...running.values()]) motion.complete()
  }

  watch([options.expanded, options.edge, options.disabled], ([, edge, disabled], [, previousEdge]) => {
    // Capture the previous on-screen frame before Vue updates the host anchor.
    snapshot = takeSnapshot()
    skipNext = disabled || edge === 'none' || edge !== previousEdge
    if (skipNext) finish()
  }, { flush: 'pre' })

  function cancel(element: Element) {
    const node = element as HTMLElement
    const motion = running.get(node)
    if (!motion) return
    running.delete(node)
    motion.surface.cancel()
    motion.content?.cancel()
    node.classList.remove('dock-surface-leaving')
    activeCount.value = running.size
  }

  function animate(element: Element, opening: boolean, done: () => void) {
    const node = element as HTMLElement
    const host = options.host.value
    const stage = options.stage.value
    const start = snapshot
    cancel(node)
    if (!host || !stage || !start || skipNext || options.disabled.value || media.matches || typeof node.animate !== 'function') {
      done()
      return
    }
    const style = getComputedStyle(node)
    const duration = durationMs(style.getPropertyValue(opening ? '--motion-expand' : '--motion-collapse'), opening ? 320 : 220)
    if (!duration) { done(); return }
    const target = opening ? options.expandedRect.value : options.compactRect.value
    const stageBox = stage.getBoundingClientRect()
    const baseX = stageBox.left + Number.parseFloat(host.style.left || '0')
    const baseY = stageBox.top + Number.parseFloat(host.style.top || '0')
    const translate = (left: number, top: number) => 'translate(' + (left - baseX) + 'px, ' + (top - baseY) + 'px)'
    const surface = node.animate([
      { width: start.width + 'px', height: start.height + 'px', transform: translate(start.left, start.top), borderRadius: start.radius },
      { width: target.width + 'px', height: target.height + 'px', transform: translate(stageBox.left + target.x, stageBox.top + target.y), borderRadius: targetRadius(style, options.edge.value, opening) },
    ], { duration, easing: style.getPropertyValue('--motion-expansion-easing').trim() || 'cubic-bezier(.22, 1, .36, 1)', fill: 'both' })
    const contentElement = node.querySelector<HTMLElement>('.dock-panel-layout')
    const content = contentElement?.animate(opening ? [
      { opacity: start.fromPanel ? start.contentOpacity : 0, offset: 0 },
      { opacity: start.fromPanel ? start.contentOpacity : 0, offset: .18 },
      { opacity: 1, offset: .82 },
      { opacity: 1, offset: 1 },
    ] : [
      { opacity: start.contentOpacity, offset: 0 },
      { opacity: 0, offset: .45 },
      { opacity: 0, offset: 1 },
    ], { duration, easing: 'ease-out', fill: 'both' })
    if (!opening) node.classList.add('dock-surface-leaving')
    const motion: RunningMotion = {
      surface, content,
      complete() {
        if (running.get(node) !== motion) return
        running.delete(node)
        // Remove a leaving node before dropping its final animation frame.
        done()
        surface.cancel()
        content?.cancel()
        node.classList.remove('dock-surface-leaving')
        activeCount.value = running.size
      },
    }
    running.set(node, motion)
    activeCount.value = running.size
    surface.finished.then(motion.complete).catch(() => {})
  }

  function onReducedMotionChange() { if (media.matches) finish() }
  media.addEventListener('change', onReducedMotionChange)
  onScopeDispose(() => {
    finish()
    media.removeEventListener('change', onReducedMotionChange)
  })

  return {
    isAnimating: computed(() => activeCount.value > 0),
    enter: (element: Element, done: () => void) => animate(element, true, done),
    leave: (element: Element, done: () => void) => animate(element, false, done),
    cancel, finish,
  }
}
