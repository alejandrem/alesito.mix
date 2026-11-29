import type { PianoKey } from './types'

export const NOTE_NAMES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B']
export const BLACK_PITCH_CLASSES = new Set([1, 3, 6, 8, 10])

export function createPianoKey(midi: number, whiteKeyIndex: number): PianoKey {
  return {
    midi,
    name: NOTE_NAMES[midi % 12],
    octave: Math.floor(midi / 12) - 1,
    isBlack: BLACK_PITCH_CLASSES.has(midi % 12),
    whiteKeyIndex,
  }
}

export function buildPianoKeys(): PianoKey[] {
  let whiteKeyIndex = 0
  return Array.from({ length: 88 }, (_, index) => {
    const midi = 21 + index
    const isBlack = BLACK_PITCH_CLASSES.has(midi % 12)
    const key = createPianoKey(midi, whiteKeyIndex)
    if (!isBlack) whiteKeyIndex += 1
    return key
  })
}
