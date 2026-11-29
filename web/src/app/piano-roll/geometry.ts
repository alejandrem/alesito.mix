import type { PianoRollNote } from '../../midi.js'
import type { CanvasPoint, NoteHitLayout, PianoKey } from './types'

export function clampPitch(pitch: number) {
  return Math.max(21, Math.min(108, Math.round(pitch)))
}

export function getCanvasPoint(
  canvas: HTMLCanvasElement | null,
  clientX: number,
  clientY: number,
): CanvasPoint | null {
  if (!canvas) return null
  const rect = canvas.getBoundingClientRect()
  const x = clientX - rect.left
  const y = clientY - rect.top
  if (x < 0 || y < 0 || x > rect.width || y > rect.height) return null
  return { x, y, width: rect.width, height: rect.height }
}

export function noteCenterX(key: PianoKey, whiteKeyW: number) {
  return key.isBlack ? key.whiteKeyIndex * whiteKeyW : (key.whiteKeyIndex + 0.5) * whiteKeyW
}

function hitHorizontal(note: PianoRollNote, layout: NoteHitLayout, x: number, y: number) {
  const pps = layout.width / layout.sps
  const keyH = layout.height / 88
  if (note.end_time < layout.start || note.start_time > layout.start + layout.sps) return false
  const idx = note.pitch - 21
  if (idx < 0 || idx > 87) return false
  const gap = 1
  const nx = (note.start_time - layout.start) * pps
  const nw = Math.max(2, (note.end_time - note.start_time) * pps - gap)
  const ny = layout.height - (idx + 1) * keyH + gap / 2
  const nh = Math.max(2, keyH - 1 - gap)
  return x >= nx && x <= nx + nw && y >= ny && y <= ny + nh
}

function hitVertical(
  note: PianoRollNote,
  layout: NoteHitLayout,
  x: number,
  y: number,
  noteByPitch: Map<number, PianoKey>,
) {
  const pps = layout.height / layout.sps
  if (note.end_time < layout.start || note.start_time > layout.start + layout.sps) return false
  const key = noteByPitch.get(note.pitch)
  if (!key) return false
  const gap = 1
  const noteHeight = Math.max(2, (note.end_time - note.start_time) * pps - gap)
  const bottom = layout.height - (note.start_time - layout.start) * pps
  const top = bottom - noteHeight
  const noteWidth = layout.whiteKeyW * (key.isBlack ? 0.55 : 0.82) - gap
  const nx = noteCenterX(key, layout.whiteKeyW) - noteWidth / 2
  const ny = Math.max(-noteHeight, top)
  const visibleHeight = Math.min(layout.height - ny, noteHeight)
  return x >= nx && x <= nx + noteWidth && y >= ny && y <= ny + visibleHeight
}

export function getNoteIndexAtPoint(
  notes: PianoRollNote[],
  point: CanvasPoint,
  layout: NoteHitLayout,
  noteByPitch: Map<number, PianoKey>,
): number {
  for (let i = notes.length - 1; i >= 0; i--) {
    const note = notes[i]
    const hit = layout.horizontal
      ? hitHorizontal(note, layout, point.x, point.y)
      : hitVertical(note, layout, point.x, point.y, noteByPitch)
    if (hit) return i
  }
  return -1
}
