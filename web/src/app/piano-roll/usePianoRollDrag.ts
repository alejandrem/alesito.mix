import { ref, type Ref } from 'vue'
import type { PianoRollNote } from '../../midi.js'
import type { DragState, PianoKey } from './types'
import { clampPitch, getCanvasPoint, getNoteIndexAtPoint } from './geometry'

export interface DragEmit {
  (e: 'noteContextMenu', payload: { index: number; note: PianoRollNote; clientX: number; clientY: number }): void
  (e: 'notePreview', payload: { index: number; note: PianoRollNote }): void
  (e: 'noteCommit', payload: { index: number; note: PianoRollNote }): void
  (e: 'notePress', payload: { index: number; note: PianoRollNote }): void
  (e: 'noteClick', payload: { index: number; note: PianoRollNote }): void
  (e: 'backgroundPress'): void
}

export interface DragOptions {
  canvas: Ref<HTMLCanvasElement | null>
  notes: () => PianoRollNote[]
  horizontal: () => boolean
  sps: () => number
  start: () => number
  whiteKeyW: () => number
  noteByPitch: () => Map<number, PianoKey>
  emit: DragEmit
}

function noteAt(notes: PianoRollNote[], index: number): PianoRollNote | null {
  return notes[index] ?? null
}

function buildHitLayout(opts: DragOptions, point: { width: number; height: number }) {
  return {
    horizontal: opts.horizontal(),
    sps: opts.sps(),
    start: opts.start(),
    width: point.width,
    height: point.height,
    whiteKeyW: opts.whiteKeyW(),
  }
}

function hitIndex(opts: DragOptions, clientX: number, clientY: number) {
  const point = getCanvasPoint(opts.canvas.value, clientX, clientY)
  if (!point) return -1
  return getNoteIndexAtPoint(opts.notes(), point, buildHitLayout(opts, point), opts.noteByPitch())
}

export function usePianoRollDrag(opts: DragOptions) {
  const dragState = ref<DragState | null>(null)

  function onCanvasContextMenu(event: MouseEvent) {
    event.preventDefault()
    const index = hitIndex(opts, event.clientX, event.clientY)
    if (index < 0) return
    const note = noteAt(opts.notes(), index)
    if (!note) return
    opts.emit('noteContextMenu', { index, note: { ...note }, clientX: event.clientX, clientY: event.clientY })
  }

  function onCanvasPointerDown(event: PointerEvent) {
    if (event.button !== 0) return
    const index = hitIndex(opts, event.clientX, event.clientY)
    if (index < 0) { opts.emit('backgroundPress'); return }
    const note = noteAt(opts.notes(), index)
    if (!note) return
    dragState.value = {
      index, startClientX: event.clientX, startClientY: event.clientY,
      origin: { ...note }, current: { ...note }, pointerId: event.pointerId,
    }
    opts.canvas.value?.setPointerCapture(event.pointerId)
    opts.emit('notePress', { index, note: { ...note } })
    event.preventDefault()
  }

  function calcDragNote(drag: DragState, event: PointerEvent, rect: DOMRect): PianoRollNote {
    const dx = event.clientX - drag.startClientX
    const dy = event.clientY - drag.startClientY
    const horizontal = opts.horizontal()
    const sps = opts.sps()
    const duration = Math.max(0.01, drag.origin.end_time - drag.origin.start_time)
    let nextStart = drag.origin.start_time
    let nextPitch = drag.origin.pitch
    if (horizontal) {
      nextStart = drag.origin.start_time + dx / (rect.width / sps)
      nextPitch = drag.origin.pitch - Math.round(dy / (rect.height / 88))
    } else {
      nextStart = drag.origin.start_time - dy / (rect.height / sps)
      nextPitch = drag.origin.pitch + Math.round(dx / Math.max(1, opts.whiteKeyW() * 0.7))
    }
    nextStart = Math.max(0, nextStart)
    nextPitch = clampPitch(nextPitch)
    return { ...drag.origin, start_time: nextStart, end_time: nextStart + duration, pitch: nextPitch }
  }

  function onCanvasPointerMove(event: PointerEvent) {
    const drag = dragState.value
    if (!drag || drag.pointerId !== event.pointerId) return
    const point = getCanvasPoint(opts.canvas.value, event.clientX, event.clientY)
    const rect = opts.canvas.value?.getBoundingClientRect()
    if (!point || !rect) return
    const dx = event.clientX - drag.startClientX
    const dy = event.clientY - drag.startClientY
    if (Math.abs(dx) < 2 && Math.abs(dy) < 2) return
    const next = calcDragNote(drag, event, rect)
    dragState.value = { ...drag, current: next }
    opts.emit('notePreview', { index: drag.index, note: next })
  }

  function finishDrag(event: PointerEvent) {
    const drag = dragState.value
    if (!drag || drag.pointerId !== event.pointerId) return
    opts.canvas.value?.releasePointerCapture?.(event.pointerId)
    const changed = Math.abs(drag.current.start_time - drag.origin.start_time) > 0.0001 || drag.current.pitch !== drag.origin.pitch
    const payload = { index: drag.index, note: { ...drag.current } }
    dragState.value = null
    if (changed) opts.emit('noteCommit', payload)
    else opts.emit('noteClick', { index: payload.index, note: { ...payload.note } })
  }

  function onCanvasPointerUp(event: PointerEvent) { finishDrag(event) }

  function onCanvasPointerCancel(event: PointerEvent) {
    const drag = dragState.value
    if (!drag || drag.pointerId !== event.pointerId) return
    opts.canvas.value?.releasePointerCapture?.(event.pointerId)
    opts.emit('notePreview', { index: drag.index, note: { ...drag.origin } })
    dragState.value = null
  }

  return {
    dragState,
    onCanvasContextMenu,
    onCanvasPointerDown,
    onCanvasPointerMove,
    onCanvasPointerUp,
    onCanvasPointerCancel,
  }
}
