import type { PianoRollNote } from '../../../midi.js'

export const NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'] as const
export const DYNAMICS = ['ppp', 'pp', 'p', 'mp', 'mf', 'f', 'ff', 'fff'] as const
export const FIGURES = ['Redonda', 'Blanca', 'Negra', 'Corchea', 'Semicorchea', 'Fusa'] as const

export const DYNAMIC_CENTERS: Record<string, number> = {
  ppp: 8, pp: 25, p: 42, mp: 57, mf: 73, f: 89, ff: 105, fff: 120,
}

export const FIGURE_FACTORS: Record<string, number> = {
  Redonda: 4, Blanca: 2, Negra: 1, Corchea: 0.5, Semicorchea: 0.25, Fusa: 0.125,
}

export function pitchToName(pitch: number) {
  return NOTE_NAMES[((pitch % 12) + 12) % 12]
}

export function pitchToOctave(pitch: number) {
  return Math.floor(pitch / 12) - 1
}

export function velocityToDynamic(velocity: number) {
  if (velocity <= 16) return 'ppp'
  if (velocity <= 33) return 'pp'
  if (velocity <= 49) return 'p'
  if (velocity <= 64) return 'mp'
  if (velocity <= 80) return 'mf'
  if (velocity <= 96) return 'f'
  if (velocity <= 112) return 'ff'
  return 'fff'
}

export function durationToFigure(duration: number, bpm: number) {
  const ratio = duration / (60 / Math.max(1, bpm || 120))
  return closestFigure(ratio)
}

function closestFigure(ratio: number): (typeof FIGURES)[number] {
  let best: (typeof FIGURES)[number] = 'Negra'
  let diff = Infinity
  for (const fig of FIGURES) {
    const d = Math.abs(ratio - FIGURE_FACTORS[fig])
    if (d < diff) { diff = d; best = fig }
  }
  return best
}

export function noteNameToPitch(name: string, octave: number) {
  const noteIndex = Math.max(0, NOTE_NAMES.indexOf(name as any))
  return Math.max(21, Math.min(108, (octave + 1) * 12 + noteIndex))
}

export function figureToDuration(figure: string, bpm: number) {
  const beat = 60 / Math.max(1, bpm || 120)
  return beat * (FIGURE_FACTORS[figure] ?? 1)
}

export function buildEditedNote(
  note: PianoRollNote,
  form: { noteName: string; octave: number; dynamic: string; figure: string },
  bpm: number,
): PianoRollNote {
  const pitch = noteNameToPitch(form.noteName, form.octave)
  const velocity = DYNAMIC_CENTERS[form.dynamic] ?? note.velocity
  const duration = figureToDuration(form.figure, bpm)
  return {
    ...note,
    pitch,
    velocity,
    amplitude: velocity / 127,
    start_time: note.start_time,
    end_time: note.start_time + Math.max(0.01, duration),
  }
}
