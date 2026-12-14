<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { PianoRollNote } from './midi.js'
import { BLACK_PITCH_CLASSES, NOTE_NAMES } from './app/piano-roll/pianoKeys'
import { drawPianoRoll } from './app/piano-roll/renderer'
import { buildNoteIndex } from './app/piano-roll/noteIndex'
import { usePianoRollDrag } from './app/piano-roll/usePianoRollDrag'
import type { PianoKey } from './app/piano-roll/types'

const props = defineProps<{
  notes: PianoRollNote[]
  currentTime: number
  duration: number
  orientation?: 'vertical' | 'horizontal'
  zoom?: number
  selectedIndex?: number | null
}>()

const emit = defineEmits<{
  noteContextMenu: [payload: { index: number; note: PianoRollNote; clientX: number; clientY: number }]
  notePreview: [payload: { index: number; note: PianoRollNote }]
  noteCommit: [payload: { index: number; note: PianoRollNote }]
  notePress: [payload: { index: number; note: PianoRollNote }]
  noteClick: [payload: { index: number; note: PianoRollNote }]
  backgroundPress: []
}>()

const canvas = ref<HTMLCanvasElement | null>(null)
const viewport = ref<HTMLElement | null>(null)
const viewportWidth = ref(0)
let resizeObserver: ResizeObserver | null = null
let themeObserver: MutationObserver | null = null
let raf = 0

const pianoKeys: PianoKey[] = Array.from({ length: 88 }, (_, index) => {
  const midi = 21 + index
  const isBlack = BLACK_PITCH_CLASSES.has(midi % 12)
  const whiteKeyIndex = Array.from({ length: index }, (_, keyIndex) => keyIndex)
    .filter((keyIndex) => !BLACK_PITCH_CLASSES.has((21 + keyIndex) % 12)).length
  return { midi, name: NOTE_NAMES[midi % 12], octave: Math.floor(midi / 12) - 1, isBlack, whiteKeyIndex }
})
const whitePianoKeys = pianoKeys.filter((key) => !key.isBlack)
const blackPianoKeys = pianoKeys.filter((key) => key.isBlack)
const reversedPianoKeys = [...pianoKeys].reverse()
const noteByPitch = new Map(pianoKeys.map((key) => [key.midi, key]))

const orientation = computed(() => props.orientation ?? 'vertical')
const secondsPerScreen = computed(() => 5 / Math.min(4, Math.max(0.25, props.zoom ?? 1)))
const effectiveKeyWidth = computed(() => Math.max(24, viewportWidth.value ? viewportWidth.value / whitePianoKeys.length : 24))
const contentWidth = computed(() => Math.max(whitePianoKeys.length * effectiveKeyWidth.value, viewportWidth.value || 320))
const noteIndex = computed(() => buildNoteIndex(props.notes))
const maxTime = computed(() => {
  let max = Math.max(props.duration, secondsPerScreen.value)
  for (const note of props.notes) if (note.end_time > max) max = note.end_time
  return max
})
const viewStartTime = computed(() => {
  const maxStart = Math.max(0, maxTime.value - secondsPerScreen.value)
  return Math.min(maxStart, Math.max(0, props.currentTime))
})

const activePitches = computed(() => {
  const active = new Set<number>()
  const time = props.currentTime
  // Solo las notas que solapan el instante actual, no las miles enteras.
  for (const index of noteIndex.value.query(time, time)) {
    const note = props.notes[index]
    if (note.start_time <= time && note.end_time > time) active.add(note.pitch)
  }
  return active
})

const { onCanvasContextMenu, onCanvasPointerDown, onCanvasPointerMove, onCanvasPointerUp, onCanvasPointerCancel } =
  usePianoRollDrag({
    canvas,
    notes: () => props.notes,
    horizontal: () => orientation.value === 'horizontal',
    sps: () => secondsPerScreen.value,
    start: () => viewStartTime.value,
    whiteKeyW: () => effectiveKeyWidth.value,
    noteByPitch: () => noteByPitch,
    emit,
  })

function scheduleDraw() {
  if (raf) return
  raf = requestAnimationFrame(() => {
    raf = 0
    try {
      drawPianoRoll({
        canvas: canvas.value,
        viewport: viewport.value,
        horizontal: orientation.value === 'horizontal',
        contentWidth: contentWidth.value,
        sps: secondsPerScreen.value,
        start: viewStartTime.value,
        notes: props.notes,
        noteIndex: noteIndex.value,
        currentTime: props.currentTime,
        selectedIndex: props.selectedIndex ?? null,
        whiteKeyW: effectiveKeyWidth.value,
        noteByPitch,
      })
    } catch (e) { console.error('PianoRoll draw error', e) }
  })
}

watch(
  () => [props.notes, props.currentTime, props.duration, props.selectedIndex, props.orientation, props.zoom, viewportWidth.value],
  scheduleDraw,
)

onMounted(() => {
  scheduleDraw()
  if (viewport.value) {
    viewportWidth.value = viewport.value.clientWidth
    resizeObserver = new ResizeObserver((entries) => {
      viewportWidth.value = entries[0]?.contentRect.width ?? viewport.value?.clientWidth ?? 0
      scheduleDraw()
    })
    resizeObserver.observe(viewport.value)
  }
  themeObserver = new MutationObserver(scheduleDraw)
  themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
})

onBeforeUnmount(() => {
  cancelAnimationFrame(raf)
  raf = 0
  resizeObserver?.disconnect()
  themeObserver?.disconnect()
})
</script>

<template>
  <div class="piano-roll-view">
    <div ref="viewport" class="piano-roll-viewport">
      <div class="piano-roll-inner" :class="{ 'is-horizontal': orientation === 'horizontal' }" :style="{ width: orientation === 'horizontal' ? '100%' : `${contentWidth}px` }">
        <div v-if="orientation === 'horizontal'" class="piano-left" aria-label="Teclado de piano vertical">
          <div
            v-for="key in reversedPianoKeys"
            :key="'h' + key.midi"
            class="piano-left-key"
            :class="{ black: key.isBlack, white: !key.isBlack, 'is-active': activePitches.has(key.midi) }"
          >
            <span v-if="key.name === 'C' || key.midi === 21 || key.midi === 108" class="piano-left-label">{{ key.name }}{{ key.octave }}</span>
          </div>
        </div>

        <canvas
          ref="canvas"
          class="piano-roll-canvas"
          role="img"
          :aria-label="`Piano roll con ${notes.length} notas; reproducción en ${currentTime.toFixed(1)} de ${duration.toFixed(1)} segundos`"
          style="touch-action: none; cursor: grab;"
          @contextmenu="onCanvasContextMenu"
          @pointerdown="onCanvasPointerDown"
          @pointermove="onCanvasPointerMove"
          @pointerup="onCanvasPointerUp"
          @pointercancel="onCanvasPointerCancel"
        ></canvas>

        <section v-if="orientation === 'vertical'" class="piano-panel" aria-label="Teclado de piano; graves a la izquierda y agudas a la derecha">
          <div class="piano-keys" :style="{ width: `${contentWidth}px`, gridTemplateColumns: `repeat(52, ${effectiveKeyWidth}px)` }" role="img" aria-label="Teclado de piano de 88 teclas">
            <div
              v-for="key in whitePianoKeys"
              :key="key.midi"
              class="piano-white-key"
              :class="{ 'octave-key': key.name === 'C', 'is-active': activePitches.has(key.midi) }"
            >
              <span v-if="key.name === 'C'">C{{ key.octave }}</span>
              <span v-else-if="key.midi === 21">A0</span>
              <span v-else-if="key.midi === 108">C8</span>
            </div>
            <span
              v-for="key in blackPianoKeys"
              :key="key.midi"
              class="piano-black-key"
              :class="{ 'is-active': activePitches.has(key.midi) }"
              :style="{ left: `${key.whiteKeyIndex * effectiveKeyWidth}px`, width: `${effectiveKeyWidth * 0.62}px` }"
            ></span>
          </div>
        </section>
      </div>
    </div>
  </div>
</template>
