import { onBeforeUnmount, reactive, watch } from 'vue'

export function useModalDrag(isOpen: () => boolean) {
  const modalPos = reactive({ x: 0, y: 0 })
  const drag = reactive({
    active: false, startX: 0, startY: 0, originX: 0, originY: 0,
  })

  function onWindowPointerMove(e: PointerEvent) {
    if (!drag.active) return
    modalPos.x = drag.originX + (e.clientX - drag.startX)
    modalPos.y = drag.originY + (e.clientY - drag.startY)
  }

  function stopDrag() {
    drag.active = false
    window.removeEventListener('pointermove', onWindowPointerMove)
    window.removeEventListener('pointerup', onWindowPointerUp)
    window.removeEventListener('pointercancel', onWindowPointerUp)
  }

  function onWindowPointerUp() {
    if (drag.active) stopDrag()
  }

  function beginDrag(clientX: number, clientY: number) {
    drag.active = true
    drag.startX = clientX
    drag.startY = clientY
    drag.originX = modalPos.x
    drag.originY = modalPos.y
    window.addEventListener('pointermove', onWindowPointerMove)
    window.addEventListener('pointerup', onWindowPointerUp)
    window.addEventListener('pointercancel', onWindowPointerUp)
  }

  watch(isOpen, (open) => {
    if (open) { modalPos.x = 0; modalPos.y = 0 }
    stopDrag()
  })

  onBeforeUnmount(stopDrag)
  return { modalPos, drag, beginDrag, stopDrag }
}
