<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { PianoRollNote } from './midi.js'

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
const noteNames = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B']
const blackPitchClasses = new Set([1, 3, 6, 8, 10])
// render loop continuo para evitar parpadeos

const secondsPerScreen = computed(() => {
  const z = Math.min(4, Math.max(0.25, props.zoom ?? 1))
  return 5 / z
})
const orientation = computed(() => props.orientation ?? 'vertical')

const pianoKeys = Array.from({ length: 88 }, (_, index) => {
  const midi = 21 + index
  const isBlack = blackPitchClasses.has(midi % 12)
  const whiteKeyIndex = Array.from({ length: index }, (_, keyIndex) => keyIndex)
    .filter((keyIndex) => !blackPitchClasses.has((21 + keyIndex) % 12)).length
  return { midi, name: noteNames[midi % 12], octave: Math.floor(midi / 12) - 1, isBlack, whiteKeyIndex }
})
const whitePianoKeys = pianoKeys.filter((key) => !key.isBlack)
const blackPianoKeys = pianoKeys.filter((key) => key.isBlack)
const reversedPianoKeys = [...pianoKeys].reverse()
const noteByPitch = new Map(pianoKeys.map((key) => [key.midi, key]))

const effectiveKeyWidth = computed(() => {
  const base = 24
  const minFill = viewportWidth.value ? viewportWidth.value / whitePianoKeys.length : base
  return Math.max(base, minFill)
})
const contentWidth = computed(() => Math.max(whitePianoKeys.length * effectiveKeyWidth.value, viewportWidth.value || 320))
const maxTime = computed(() => Math.max(props.duration, ...props.notes.map((n) => n.end_time), secondsPerScreen.value))
const viewStartTime = computed(() => {
  const maxStart = Math.max(0, maxTime.value - secondsPerScreen.value)
  return Math.min(maxStart, Math.max(0, props.currentTime))
})

const activePitches = computed(() => {
  const active = new Set<number>()
  for (const note of props.notes) {
    if (note.start_time <= props.currentTime && note.end_time > props.currentTime) active.add(note.pitch)
  }
  return active
})

const dragState = ref<{
  index: number
  startClientX: number
  startClientY: number
  origin: PianoRollNote
  current: PianoRollNote
  pointerId: number
} | null>(null)

function clampPitch(pitch: number) {
  return Math.max(21, Math.min(108, Math.round(pitch)))
}

function getCanvasPoint(clientX: number, clientY: number) {
  const element = canvas.value
  if (!element) return null
  const rect = element.getBoundingClientRect()
  const x = clientX - rect.left
  const y = clientY - rect.top
  if (x < 0 || y < 0 || x > rect.width || y > rect.height) return null
  return { x, y, width: rect.width, height: rect.height }
}

function getNoteIndexAtPoint(clientX: number, clientY: number): number {
  const point = getCanvasPoint(clientX, clientY)
  if (!point) return -1
  const { x, y, width, height } = point
  const horizontal = orientation.value === 'horizontal'
  const sps = secondsPerScreen.value
  const start = viewStartTime.value

  // iterate topmost last; notes are drawn in order, later draw over earlier
  for (let i = props.notes.length - 1; i >= 0; i--) {
    const note = props.notes[i]
    if (horizontal) {
      const pps = width / sps
      const keyH = height / 88
      if (note.end_time < start || note.start_time > start + sps) continue
      const idx = note.pitch - 21
      if (idx < 0 || idx > 87) continue
      const gap = 1
      const nx = (note.start_time - start) * pps
      const nw = Math.max(2, (note.end_time - note.start_time) * pps - gap)
      const ny = height - (idx + 1) * keyH + gap / 2
      const nh = Math.max(2, keyH - 1 - gap)
      if (x >= nx && x <= nx + nw && y >= ny && y <= ny + nh) return i
    } else {
      const whiteKeyW = effectiveKeyWidth.value
      const pps = height / sps
      if (note.end_time < start || note.start_time > start + sps) continue
      const key = noteByPitch.get(note.pitch)
      if (!key) continue
      const gap = 1
      const noteHeight = Math.max(2, (note.end_time - note.start_time) * pps - gap)
      const bottom = height - (note.start_time - start) * pps
      const top = bottom - noteHeight
      const noteWidth = whiteKeyW * (key.isBlack ? 0.55 : 0.82) - gap
      const centerX = key.isBlack ? key.whiteKeyIndex * whiteKeyW : (key.whiteKeyIndex + 0.5) * whiteKeyW
      const nx = centerX - noteWidth / 2
      const ny = Math.max(-noteHeight, top)
      const visibleHeight = Math.min(height - ny, noteHeight)
      if (x >= nx && x <= nx + noteWidth && y >= ny && y <= ny + visibleHeight) return i
    }
  }
  return -1
}

// Controles de zoom/pan eliminados por decisión de UI.

function noteAt(index: number): PianoRollNote | null {
  return props.notes[index] ?? null
}

function onCanvasContextMenu(event: MouseEvent) {
  event.preventDefault()
  const index = getNoteIndexAtPoint(event.clientX, event.clientY)
  if (index < 0) return
  const note = noteAt(index)
  if (!note) return
  emit('noteContextMenu', { index, note: { ...note }, clientX: event.clientX, clientY: event.clientY })
}

function onCanvasPointerDown(event: PointerEvent) {
  if (event.button !== 0) return
  const index = getNoteIndexAtPoint(event.clientX, event.clientY)
  if (index < 0) {
    emit('backgroundPress')
    return
  }
  const note = noteAt(index)
  if (!note) return
  dragState.value = {
    index,
    startClientX: event.clientX,
    startClientY: event.clientY,
    origin: { ...note },
    current: { ...note },
    pointerId: event.pointerId,
  }
  canvas.value?.setPointerCapture(event.pointerId)
  emit('notePress', { index, note: { ...note } })
  event.preventDefault()
}

function onCanvasPointerMove(event: PointerEvent) {
  const drag = dragState.value
  if (!drag || drag.pointerId !== event.pointerId) return
  const point = getCanvasPoint(event.clientX, event.clientY)
  const rect = canvas.value?.getBoundingClientRect()
  if (!point || !rect) return

  const dx = event.clientX - drag.startClientX
  const dy = event.clientY - drag.startClientY
  if (Math.abs(dx) < 2 && Math.abs(dy) < 2) return

  const horizontal = orientation.value === 'horizontal'
  const sps = secondsPerScreen.value
  const duration = Math.max(0.01, drag.origin.end_time - drag.origin.start_time)
  let nextStart = drag.origin.start_time
  let nextPitch = drag.origin.pitch

  if (horizontal) {
    const pps = rect.width / sps
    const keyH = rect.height / 88
    nextStart = drag.origin.start_time + dx / pps
    nextPitch = drag.origin.pitch - Math.round(dy / keyH)
  } else {
    const pps = rect.height / sps
    const whiteKeyW = effectiveKeyWidth.value
    nextStart = drag.origin.start_time - dy / pps
    // estimate pitch delta from x movement by white-key steps
    const pitchDelta = Math.round(dx / Math.max(1, whiteKeyW * 0.7))
    nextPitch = drag.origin.pitch + pitchDelta
  }

  nextStart = Math.max(0, nextStart)
  nextPitch = clampPitch(nextPitch)

  const next: PianoRollNote = {
    ...drag.origin,
    start_time: nextStart,
    end_time: nextStart + duration,
    pitch: nextPitch,
  }
  dragState.value = { ...drag, current: next }
  emit('notePreview', { index: drag.index, note: next })
}

function finishDrag(event: PointerEvent) {
  const drag = dragState.value
  if (!drag || drag.pointerId !== event.pointerId) return
  canvas.value?.releasePointerCapture?.(event.pointerId)
  const changed =
    Math.abs(drag.current.start_time - drag.origin.start_time) > 0.0001 ||
    drag.current.pitch !== drag.origin.pitch
  const payload = { index: drag.index, note: { ...drag.current } }
  dragState.value = null
  if (changed) emit('noteCommit', payload)
  else emit('noteClick', { index: payload.index, note: { ...payload.note } })
}

function onCanvasPointerUp(event: PointerEvent) {
  finishDrag(event)
}

function onCanvasPointerCancel(event: PointerEvent) {
  const drag = dragState.value
  if (!drag || drag.pointerId !== event.pointerId) return
  canvas.value?.releasePointerCapture?.(event.pointerId)
  // revert preview
  emit('notePreview', { index: drag.index, note: { ...drag.origin } })
  dragState.value = null
}

function drawPianoRoll() {
  const element = canvas.value
  const context = element?.getContext('2d')
  if (!element || !context) return

  const horizontal = orientation.value === 'horizontal'
  const width = horizontal ? (element.clientWidth || (viewport.value?.clientWidth || 320)) : contentWidth.value
  const height = element.clientHeight
  if (!width || !height) return

  const pixelRatio = window.devicePixelRatio || 1
  const pixelWidth = Math.round(width * pixelRatio)
  const pixelHeight = Math.round(height * pixelRatio)
  if (element.width !== pixelWidth || element.height !== pixelHeight) {
    element.width = pixelWidth
    element.height = pixelHeight
  }
  element.style.width = `${width}px`
  context.setTransform(pixelRatio, 0, 0, pixelRatio, 0, 0)

  const dark = document.documentElement.dataset.theme === 'dark'
  const background = dark ? '#111111' : '#ffffff'
  const grid = dark ? '#252525' : '#ededed'
  const majorGrid = dark ? '#353535' : '#d8d8d8'
  context.clearRect(0, 0, width, height)
  context.fillStyle = background
  context.fillRect(0, 0, width, height)

  const sps = secondsPerScreen.value
  const start = viewStartTime.value
  const end = start + sps

  function drawImpact(ctx: CanvasRenderingContext2D, cx: number, cy: number, elapsed: number, strength: number, vertical: boolean) {
    const attack = Math.max(0, 1 - elapsed / 0.16)
    const pulse = 0.75 + 0.25 * Math.sin(props.currentTime * 14 + cx * 0.08)
    const intensity = Math.min(1, (0.72 + attack * 0.55) * pulse) * strength
    const seedBase = Math.floor(cx * 10 + cy * 13)

    const rand = (i: number) => {
      const s = Math.sin(seedBase * 999 + i * 127.1 + Math.floor(props.currentTime * 18) * 0.7) * 43758.5453
      return s - Math.floor(s)
    }

    ctx.save()
    ctx.globalCompositeOperation = 'screen'

    // Núcleo brillante
    const coreR = 8 + attack * 18 + intensity * 8
    const core = ctx.createRadialGradient(cx, cy, 0, cx, cy, coreR)
    core.addColorStop(0, `rgba(255,255,255,${Math.min(1, 0.95 * intensity)})`)
    core.addColorStop(0.4, `rgba(255,255,255,${0.45 * intensity})`)
    core.addColorStop(1, 'rgba(255,255,255,0)')
    ctx.fillStyle = core
    ctx.beginPath()
    ctx.arc(cx, cy, coreR, 0, Math.PI * 2)
    ctx.fill()

    // Destello irregular / rayos aleatorios
    const spikes = 10
    for (let i = 0; i < spikes; i++) {
      const a = (i / spikes) * Math.PI * 2 + rand(i) * 0.8
      const len = (10 + rand(i + 30) * 28) * (0.7 + intensity * 0.8)
      const w = 1.5 + rand(i + 60) * 3.5
      const x2 = cx + Math.cos(a) * len
      const y2 = cy + Math.sin(a) * len * (vertical ? 0.55 : 1)
      const x3 = cx + Math.cos(a + 0.35) * (len * 0.35)
      const y3 = cy + Math.sin(a + 0.35) * (len * 0.35) * (vertical ? 0.55 : 1)
      ctx.fillStyle = `rgba(255,255,255,${(0.25 + rand(i + 90) * 0.55) * intensity})`
      ctx.beginPath()
      ctx.moveTo(cx + Math.cos(a - 0.2) * w, cy + Math.sin(a - 0.2) * w)
      ctx.lineTo(x2, y2)
      ctx.lineTo(x3, y3)
      ctx.closePath()
      ctx.fill()
    }

    // Chispas
    for (let i = 0; i < 6; i++) {
      const a = rand(i + 200) * Math.PI * 2
      const dist = 8 + rand(i + 230) * 24 * intensity
      const sx = cx + Math.cos(a) * dist
      const sy = cy + Math.sin(a) * dist * (vertical ? 0.6 : 1)
      const sr = 1 + rand(i + 260) * 2.5
      ctx.fillStyle = `rgba(255,255,255,${(0.35 + rand(i + 290) * 0.65) * intensity})`
      ctx.beginPath()
      ctx.arc(sx, sy, sr, 0, Math.PI * 2)
      ctx.fill()
    }

    ctx.restore()
  }

  if (horizontal) {
    // Tiempo en X, pitch en Y (graves abajo), piano a la izquierda (visual fuera del canvas)
    const pps = width / sps
    const keyH = height / 88
    // grid de pitch
    for (let i = 0; i <= 88; i++) {
      const y = Math.round(height - i * keyH) + 0.5
      context.strokeStyle = grid
      context.beginPath(); context.moveTo(0, y); context.lineTo(width, y); context.stroke()
    }
    // grid de tiempo
    const firstGridTime = Math.floor(start * 2) / 2
    for (let time = firstGridTime; time <= end; time += 0.5) {
      const x = (time - start) * pps
      if (x < 0 || x > width) continue
      context.strokeStyle = Math.abs(time - Math.round(time)) < 0.001 ? majorGrid : grid
      context.beginPath(); context.moveTo(Math.round(x) + 0.5, 0); context.lineTo(Math.round(x) + 0.5, height); context.stroke()
    }
    for (let i = 0; i < props.notes.length; i++) {
      const note = props.notes[i]
      if (note.end_time < start || note.start_time > end) continue
      const idx = note.pitch - 21
      if (idx < 0 || idx > 87) continue
      const gap = 1
      const x = (note.start_time - start) * pps
      const w = Math.max(2, (note.end_time - note.start_time) * pps - gap)
      const y = height - (idx + 1) * keyH + gap / 2
      const h = Math.max(2, keyH - 1 - gap)
      const selected = props.selectedIndex === i
      const vel = 0.58 + (Math.max(1, note.velocity) / 127) * 0.34
      context.fillStyle = dark ? `rgba(245,245,245,${selected ? 0.95 : vel})` : `rgba(17,17,17,${selected ? 0.95 : vel})`
      context.fillRect(x, y, w, h)
      if (selected) {
        context.strokeStyle = dark ? '#111111' : '#666666'
        context.lineWidth = 3
        context.strokeRect(x - 0.5, y - 0.5, w + 1, h + 1)
        context.strokeStyle = '#ffffff'
        context.lineWidth = 1.5
        context.strokeRect(x - 0.5, y - 0.5, w + 1, h + 1)
      } else {
        context.strokeStyle = dark ? '#ffffff' : '#000000'
        context.lineWidth = 1
        context.strokeRect(x, y, w, h)
      }
    }
    // Impactos al tocar el playhead
    for (const note of props.notes) {
      if (!(note.start_time <= props.currentTime && note.end_time > props.currentTime)) continue
      const idx = note.pitch - 21
      if (idx < 0 || idx > 87) continue
      const gap = 1
      const y = height - (idx + 1) * keyH + gap / 2
      const h = Math.max(2, keyH - 1 - gap)
      const elapsed = Math.max(0, props.currentTime - note.start_time)
      const strength = 0.5 + (Math.max(1, note.velocity) / 127) * 0.5
      drawImpact(context, 1, y + h / 2, elapsed, strength, false)
    }

    // playhead fijo a la izquierda
    context.strokeStyle = dark ? '#ffffff' : '#111111'
    context.lineWidth = 2
    context.beginPath(); context.moveTo(1, 0); context.lineTo(1, height); context.stroke()
  } else {
    const whiteKeyW = effectiveKeyWidth.value
    const pps = height / sps
    // grid pitch
    context.lineWidth = 1
    for (let index = 0; index <= 52; index += 1) {
      const x = Math.round(index * whiteKeyW) + 0.5
      context.strokeStyle = grid
      context.beginPath(); context.moveTo(x, 0); context.lineTo(x, height); context.stroke()
    }
    // grid tiempo
    const firstGridTime = Math.floor(start * 2) / 2
    for (let time = firstGridTime; time <= end; time += 0.5) {
      const y = height - (time - start) * pps
      if (y < 0 || y > height) continue
      context.strokeStyle = Math.abs(time - Math.round(time)) < 0.001 ? majorGrid : grid
      context.beginPath(); context.moveTo(0, Math.round(y) + 0.5); context.lineTo(width, Math.round(y) + 0.5); context.stroke()
    }

    if (props.notes.length === 0) {
      context.fillStyle = dark ? '#888888' : '#999999'
      context.font = '12px "DM Mono", monospace'
      context.textAlign = 'center'
      context.fillText('Carga un archivo MIDI o MP3 para ver caer las notas', Math.min(width, (viewport.value?.clientWidth || width)) / 2, height / 2)
    }

    for (let i = 0; i < props.notes.length; i++) {
      const note = props.notes[i]
      if (note.end_time < start || note.start_time > end) continue
      const key = noteByPitch.get(note.pitch)
      if (!key) continue
      const gap = 1
      const noteHeight = Math.max(2, (note.end_time - note.start_time) * pps - gap)
      const bottom = height - (note.start_time - start) * pps
      const top = bottom - noteHeight
      if (bottom < -2 || top > height + 2) continue
      const noteWidth = whiteKeyW * (key.isBlack ? 0.55 : 0.82) - gap
      const centerX = key.isBlack ? key.whiteKeyIndex * whiteKeyW : (key.whiteKeyIndex + 0.5) * whiteKeyW
      const x = centerX - noteWidth / 2
      const y = Math.max(-noteHeight, top)
      const visibleHeight = Math.min(height - y, noteHeight)
      if (visibleHeight <= 0 || noteWidth <= 0) continue
      const selected = props.selectedIndex === i
      const velocityOpacity = selected ? 0.95 : 0.58 + (Math.max(1, note.velocity) / 127) * 0.34
      context.fillStyle = dark ? `rgba(245,245,245,${velocityOpacity})` : `rgba(17,17,17,${velocityOpacity})`
      const cornerRadius = Math.max(0, Math.min(4, noteWidth / 2, visibleHeight / 2))
      context.beginPath(); context.roundRect(x, y, noteWidth, visibleHeight, cornerRadius); context.fill()
      if (selected) {
        context.strokeStyle = dark ? '#111111' : '#666666'
        context.lineWidth = 3
        context.stroke()
        context.strokeStyle = '#ffffff'
        context.lineWidth = 1.5
        context.stroke()
      } else {
        context.strokeStyle = dark ? '#ffffff' : '#000000'; context.lineWidth = 1; context.stroke()
      }
    }

    // Impactos al tocar el playhead
    const playheadY = height - 1
    for (const note of props.notes) {
      if (!(note.start_time <= props.currentTime && note.end_time > props.currentTime)) continue
      if (note.end_time < start || note.start_time > end) continue
      const key = noteByPitch.get(note.pitch)
      if (!key) continue
      const centerX = key.isBlack ? key.whiteKeyIndex * whiteKeyW : (key.whiteKeyIndex + 0.5) * whiteKeyW
      const elapsed = Math.max(0, props.currentTime - note.start_time)
      const strength = 0.5 + (Math.max(1, note.velocity) / 127) * 0.5
      drawImpact(context, centerX, playheadY, elapsed, strength, true)
    }

    // Línea de reproducción fija en la base (pegada al teclado)
    context.strokeStyle = dark ? '#ffffff' : '#111111'; context.lineWidth = 2
    context.beginPath(); context.moveTo(0, playheadY - 0.5); context.lineTo(width, playheadY - 0.5); context.stroke()
  }
}

let raf = 0
function scheduleDraw() {
  if (raf) return
  raf = requestAnimationFrame(() => {
    raf = 0
    try { drawPianoRoll() } catch (e) { console.error('PianoRoll draw error', e) }
  })
}

// Solo redibujamos cuando algo cambia. Antes había un bucle rAF permanente que
// repintaba el canvas entero (grid + notas) incluso en reposo, y en WebKit eso
// hundía la UI a ~5 fps.
watch(
  () => [
    props.notes,
    props.currentTime,
    props.duration,
    props.selectedIndex,
    props.orientation,
    props.zoom,
    viewportWidth.value,
  ],
  scheduleDraw,
)

let themeObserver: MutationObserver | null = null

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
  themeObserver.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['data-theme'],
  })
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
