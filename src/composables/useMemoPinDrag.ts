import { onBeforeUnmount, ref, type Ref } from 'vue'

interface Gesture {
  id: string
  pointer: number
  handle: HTMLElement
  startX: number
  startY: number
  x: number
  y: number
}

export function useMemoPinDrag(
  list: Ref<HTMLElement | undefined>,
  blocked: () => boolean,
  reorder: (source: string, target: string, after: boolean) => Promise<void>,
) {
  const draggedPin = ref<string>()
  const dropTarget = ref<{ id: string; after: boolean }>()
  let gesture: Gesture | undefined
  let scrollFrame = 0

  function hitTest(x: number, y: number) {
    const row = document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-pin-id]')
    const id = row?.dataset.pinId
    if (!row || !id || id === gesture?.id || !list.value?.contains(row)) return
    const bounds = row.getBoundingClientRect()
    return { id, after: y >= bounds.top + bounds.height / 2 }
  }

  function scrollAtEdge() {
    scrollFrame = 0
    const container = list.value
    if (!container || !gesture || !draggedPin.value) return
    const bounds = container.getBoundingClientRect()
    const { x, y } = gesture
    if (x < bounds.left || x > bounds.right || y < bounds.top || y > bounds.bottom) return
    const delta = y < bounds.top + 24 ? -8 : y > bounds.bottom - 24 ? 8 : 0
    if (!delta) return
    const previous = container.scrollTop
    container.scrollTop += delta
    if (container.scrollTop === previous) return
    dropTarget.value = hitTest(x, y)
    scrollFrame = requestAnimationFrame(scrollAtEdge)
  }

  function begin(event: PointerEvent, id: string) {
    if (event.button !== 0 || gesture || blocked()) return
    const handle = event.currentTarget as HTMLElement
    handle.setPointerCapture(event.pointerId)
    gesture = { id, pointer: event.pointerId, handle, startX: event.clientX, startY: event.clientY, x: event.clientX, y: event.clientY }
    event.preventDefault()
  }

  function move(event: PointerEvent) {
    if (!gesture || gesture.pointer !== event.pointerId) return
    const { clientX: x, clientY: y } = event
    if (!draggedPin.value && Math.hypot(x - gesture.startX, y - gesture.startY) < 4) return
    draggedPin.value = gesture.id
    gesture.x = x
    gesture.y = y
    dropTarget.value = hitTest(x, y)
    if (!scrollFrame) scrollFrame = requestAnimationFrame(scrollAtEdge)
  }

  function clear() {
    const active = gesture
    gesture = undefined
    draggedPin.value = undefined
    dropTarget.value = undefined
    cancelAnimationFrame(scrollFrame)
    scrollFrame = 0
    if (active?.handle.hasPointerCapture(active.pointer)) active.handle.releasePointerCapture(active.pointer)
  }

  function finish(event: PointerEvent) {
    if (!gesture || gesture.pointer !== event.pointerId) return
    const source = draggedPin.value
    const target = source && hitTest(event.clientX, event.clientY)
    clear()
    if (source && target) void reorder(source, target.id, target.after)
  }

  function cancel(event: PointerEvent) {
    if (gesture?.pointer === event.pointerId) clear()
  }

  onBeforeUnmount(clear)
  return { draggedPin, dropTarget, begin, move, finish, cancel, clear }
}
