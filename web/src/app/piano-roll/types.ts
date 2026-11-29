import type { PianoRollNote } from '../../midi.js'

export interface PianoKey {
  midi: number
  name: string
  octave: number
  isBlack: boolean
  whiteKeyIndex: number
}

export interface DragState {
  index: number
  startClientX: number
  startClientY: number
  origin: PianoRollNote
  current: PianoRollNote
  pointerId: number
}

export interface CanvasPoint {
  x: number
  y: number
  width: number
  height: number
}

export interface NoteHitLayout {
  horizontal: boolean
  sps: number
  start: number
  width: number
  height: number
  whiteKeyW: number
}

export interface RenderColors {
  dark: boolean
  background: string
  grid: string
  majorGrid: string
}
