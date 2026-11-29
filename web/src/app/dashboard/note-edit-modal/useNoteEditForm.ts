import { computed, reactive, watch } from 'vue'
import type { PianoRollNote } from '../../../midi.js'
import {
  buildEditedNote,
  durationToFigure,
  pitchToName,
  pitchToOctave,
  velocityToDynamic,
} from './noteUtils'

export interface NoteEditProps {
  open: boolean
  note: PianoRollNote | null
  index: number
  bpm: number
}

export type NoteEditSavePayload = {
  index: number
  note: PianoRollNote
  applyToSisters: boolean
  originalPitch: number
}

export function useNoteEditForm(
  props: NoteEditProps,
  emit: (e: 'save', payload: NoteEditSavePayload) => void,
) {
  const form = reactive({
    dynamic: 'mf', figure: 'Negra', noteName: 'C', octave: 4, applyToSisters: false,
  })

  const originalPitch = computed(() => props.note?.pitch ?? 60)

  function syncForm() {
    if (!props.open || !props.note) return
    const n = props.note
    form.dynamic = velocityToDynamic(n.velocity)
    form.figure = durationToFigure(Math.max(0, n.end_time - n.start_time), props.bpm)
    form.noteName = pitchToName(n.pitch)
    form.octave = pitchToOctave(n.pitch)
    form.applyToSisters = false
  }

  watch(() => [props.open, props.note, props.index] as const, syncForm, { immediate: true })

  const info = computed(() => buildInfo(props.note))
  function onSave() {
    if (!props.note) return
    const note = buildEditedNote(props.note, form, props.bpm)
    emit('save', { index: props.index, note, applyToSisters: form.applyToSisters, originalPitch: originalPitch.value })
  }

  return { form, originalPitch, info, onSave }
}

function buildInfo(n: PianoRollNote | null) {
  if (!n) return null
  const duration = Math.max(0, n.end_time - n.start_time)
  return {
    name: `${pitchToName(n.pitch)}${pitchToOctave(n.pitch)}`,
    pitch: n.pitch,
    octave: pitchToOctave(n.pitch),
    start: n.start_time,
    end: n.end_time,
    duration,
    dynamic: velocityToDynamic(n.velocity).toUpperCase(),
    velocity: n.velocity,
  }
}
