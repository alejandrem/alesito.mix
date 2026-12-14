import type { PianoRollNote } from '../../midi.js'
import type { PianoKey, RenderColors } from './types'
import { noteCenterX } from './geometry'
import type { NoteIndex } from './noteIndex'

export interface RenderState {
  ctx: CanvasRenderingContext2D
  width: number
  height: number
  dark: boolean
  colors: RenderColors
  notes: PianoRollNote[]
  /** Índices de notas que solapan la ventana visible, ya ordenados. */
  visibleIndices: number[]
  currentTime: number
  selectedIndex: number | null
  sps: number
  start: number
  end: number
  whiteKeyW: number
  noteByPitch: Map<number, PianoKey>
  viewportWidth: number
}

export function getRenderColors(dark: boolean): RenderColors {
  return {
    dark,
    background: dark ? '#111111' : '#ffffff',
    grid: dark ? '#252525' : '#ededed',
    majorGrid: dark ? '#353535' : '#d8d8d8',
  }
}

export function resizeCanvas(
  element: HTMLCanvasElement,
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
) {
  const pixelRatio = window.devicePixelRatio || 1
  const pixelWidth = Math.round(width * pixelRatio)
  const pixelHeight = Math.round(height * pixelRatio)
  if (element.width !== pixelWidth || element.height !== pixelHeight) {
    element.width = pixelWidth
    element.height = pixelHeight
  }
  element.style.width = `${width}px`
  ctx.setTransform(pixelRatio, 0, 0, pixelRatio, 0, 0)
}

function impactRand(seedBase: number, i: number, currentTime: number) {
  const s = Math.sin(seedBase * 999 + i * 127.1 + Math.floor(currentTime * 18) * 0.7) * 43758.5453
  return s - Math.floor(s)
}

function drawImpactCore(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  attack: number,
  intensity: number,
) {
  const coreR = 8 + attack * 18 + intensity * 8
  const core = ctx.createRadialGradient(cx, cy, 0, cx, cy, coreR)
  core.addColorStop(0, `rgba(255,255,255,${Math.min(1, 0.95 * intensity)})`)
  core.addColorStop(0.4, `rgba(255,255,255,${0.45 * intensity})`)
  core.addColorStop(1, 'rgba(255,255,255,0)')
  ctx.fillStyle = core
  ctx.beginPath()
  ctx.arc(cx, cy, coreR, 0, Math.PI * 2)
  ctx.fill()
}

function drawImpactSpikes(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  intensity: number,
  vertical: boolean,
  seedBase: number,
  currentTime: number,
) {
  for (let i = 0; i < 10; i++) {
    const rand = (n: number) => impactRand(seedBase, n, currentTime)
    const a = (i / 10) * Math.PI * 2 + rand(i) * 0.8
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
}

function drawImpactSparks(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  intensity: number,
  vertical: boolean,
  seedBase: number,
  currentTime: number,
) {
  for (let i = 0; i < 6; i++) {
    const rand = (n: number) => impactRand(seedBase, n, currentTime)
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
}

export function drawImpact(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  elapsed: number,
  strength: number,
  vertical: boolean,
  currentTime: number,
) {
  const attack = Math.max(0, 1 - elapsed / 0.16)
  const pulse = 0.75 + 0.25 * Math.sin(currentTime * 14 + cx * 0.08)
  const intensity = Math.min(1, (0.72 + attack * 0.55) * pulse) * strength
  const seedBase = Math.floor(cx * 10 + cy * 13)
  ctx.save()
  ctx.globalCompositeOperation = 'screen'
  drawImpactCore(ctx, cx, cy, attack, intensity)
  drawImpactSpikes(ctx, cx, cy, intensity, vertical, seedBase, currentTime)
  drawImpactSparks(ctx, cx, cy, intensity, vertical, seedBase, currentTime)
  ctx.restore()
}

function drawHorizontalGrid(state: RenderState) {
  const { ctx, width, height, colors, sps, start, end } = state
  const pps = width / sps
  const keyH = height / 88
  for (let i = 0; i <= 88; i++) {
    const y = Math.round(height - i * keyH) + 0.5
    ctx.strokeStyle = colors.grid
    ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(width, y); ctx.stroke()
  }
  const first = Math.floor(start * 2) / 2
  for (let time = first; time <= end; time += 0.5) {
    const x = (time - start) * pps
    if (x < 0 || x > width) continue
    ctx.strokeStyle = Math.abs(time - Math.round(time)) < 0.001 ? colors.majorGrid : colors.grid
    ctx.beginPath(); ctx.moveTo(Math.round(x) + 0.5, 0); ctx.lineTo(Math.round(x) + 0.5, height); ctx.stroke()
  }
}

function noteFill(dark: boolean, selected: boolean, velocity: number) {
  const vel = 0.58 + (Math.max(1, velocity) / 127) * 0.34
  const alpha = selected ? 0.95 : vel
  return dark ? `rgba(245,245,245,${alpha})` : `rgba(17,17,17,${alpha})`
}

function strokeSelected(ctx: CanvasRenderingContext2D, dark: boolean, x: number, y: number, w: number, h: number) {
  ctx.strokeStyle = dark ? '#111111' : '#666666'
  ctx.lineWidth = 3
  ctx.strokeRect(x - 0.5, y - 0.5, w + 1, h + 1)
  ctx.strokeStyle = '#ffffff'
  ctx.lineWidth = 1.5
  ctx.strokeRect(x - 0.5, y - 0.5, w + 1, h + 1)
}

function drawHorizontalNotes(state: RenderState) {
  const { ctx, width, height, dark, notes, visibleIndices, selectedIndex, sps, start, end } = state
  const pps = width / sps
  const keyH = height / 88
  for (const i of visibleIndices) {
    const note = notes[i]
    if (note.end_time < start || note.start_time > end) continue
    const idx = note.pitch - 21
    if (idx < 0 || idx > 87) continue
    const gap = 1
    const x = (note.start_time - start) * pps
    const w = Math.max(2, (note.end_time - note.start_time) * pps - gap)
    const y = height - (idx + 1) * keyH + gap / 2
    const h = Math.max(2, keyH - 1 - gap)
    const selected = selectedIndex === i
    ctx.fillStyle = noteFill(dark, selected, note.velocity)
    ctx.fillRect(x, y, w, h)
    if (selected) strokeSelected(ctx, dark, x, y, w, h)
    else {
      ctx.strokeStyle = dark ? '#ffffff' : '#000000'
      ctx.lineWidth = 1
      ctx.strokeRect(x, y, w, h)
    }
  }
}

function drawHorizontalImpacts(state: RenderState) {
  const { ctx, height, notes, visibleIndices, currentTime } = state
  const keyH = height / 88
  for (const index of visibleIndices) {
    const note = notes[index]
    if (!(note.start_time <= currentTime && note.end_time > currentTime)) continue
    const idx = note.pitch - 21
    if (idx < 0 || idx > 87) continue
    const gap = 1
    const y = height - (idx + 1) * keyH + gap / 2
    const h = Math.max(2, keyH - 1 - gap)
    const elapsed = Math.max(0, currentTime - note.start_time)
    const strength = 0.5 + (Math.max(1, note.velocity) / 127) * 0.5
    drawImpact(ctx, 1, y + h / 2, elapsed, strength, false, currentTime)
  }
}

function drawHorizontalPlayhead(state: RenderState) {
  const { ctx, height, dark } = state
  ctx.strokeStyle = dark ? '#ffffff' : '#111111'
  ctx.lineWidth = 2
  ctx.beginPath(); ctx.moveTo(1, 0); ctx.lineTo(1, height); ctx.stroke()
}

export function drawHorizontal(state: RenderState) {
  drawHorizontalGrid(state)
  drawHorizontalNotes(state)
  drawHorizontalImpacts(state)
  drawHorizontalPlayhead(state)
}

function drawVerticalGrid(state: RenderState) {
  const { ctx, width, height, colors, whiteKeyW, sps, start, end } = state
  const pps = height / sps
  ctx.lineWidth = 1
  for (let index = 0; index <= 52; index += 1) {
    const x = Math.round(index * whiteKeyW) + 0.5
    ctx.strokeStyle = colors.grid
    ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, height); ctx.stroke()
  }
  const first = Math.floor(start * 2) / 2
  for (let time = first; time <= end; time += 0.5) {
    const y = height - (time - start) * pps
    if (y < 0 || y > height) continue
    ctx.strokeStyle = Math.abs(time - Math.round(time)) < 0.001 ? colors.majorGrid : colors.grid
    ctx.beginPath(); ctx.moveTo(0, Math.round(y) + 0.5); ctx.lineTo(width, Math.round(y) + 0.5); ctx.stroke()
  }
}

function drawEmptyState(state: RenderState) {
  if (state.notes.length > 0) return
  const { ctx, width, height, dark, viewportWidth } = state
  ctx.fillStyle = dark ? '#888888' : '#999999'
  ctx.font = '12px "DM Mono", monospace'
  ctx.textAlign = 'center'
  ctx.fillText('Carga un archivo MIDI o MP3 para ver caer las notas', Math.min(width, viewportWidth || width) / 2, height / 2)
}

function verticalNoteRect(note: PianoRollNote, key: PianoKey, state: RenderState) {
  const { height, whiteKeyW, sps, start } = state
  const pps = height / sps
  const gap = 1
  const noteHeight = Math.max(2, (note.end_time - note.start_time) * pps - gap)
  const bottom = height - (note.start_time - start) * pps
  const top = bottom - noteHeight
  const noteWidth = whiteKeyW * (key.isBlack ? 0.55 : 0.82) - gap
  const x = noteCenterX(key, whiteKeyW) - noteWidth / 2
  const y = Math.max(-noteHeight, top)
  const visibleHeight = Math.min(height - y, noteHeight)
  return { x, y, noteWidth, visibleHeight, noteHeight, bottom, top }
}

function drawVerticalNotes(state: RenderState) {
  const { ctx, height, dark, notes, visibleIndices, selectedIndex, start, end, noteByPitch } = state
  for (const i of visibleIndices) {
    const note = notes[i]
    if (note.end_time < start || note.start_time > end) continue
    const key = noteByPitch.get(note.pitch)
    if (!key) continue
    const r = verticalNoteRect(note, key, state)
    if (r.bottom < -2 || r.top > height + 2 || r.visibleHeight <= 0 || r.noteWidth <= 0) continue
    const selected = selectedIndex === i
    ctx.fillStyle = noteFill(dark, selected, note.velocity)
    const cornerRadius = Math.max(0, Math.min(4, r.noteWidth / 2, r.visibleHeight / 2))
    ctx.beginPath(); ctx.roundRect(r.x, r.y, r.noteWidth, r.visibleHeight, cornerRadius); ctx.fill()
    if (selected) {
      ctx.strokeStyle = dark ? '#111111' : '#666666'
      ctx.lineWidth = 3
      ctx.stroke()
      ctx.strokeStyle = '#ffffff'
      ctx.lineWidth = 1.5
      ctx.stroke()
    } else {
      ctx.strokeStyle = dark ? '#ffffff' : '#000000'; ctx.lineWidth = 1; ctx.stroke()
    }
  }
}

function drawVerticalImpacts(state: RenderState) {
  const { ctx, height, notes, visibleIndices, currentTime, start, end, noteByPitch, whiteKeyW } = state
  const playheadY = height - 1
  for (const index of visibleIndices) {
    const note = notes[index]
    if (!(note.start_time <= currentTime && note.end_time > currentTime)) continue
    if (note.end_time < start || note.start_time > end) continue
    const key = noteByPitch.get(note.pitch)
    if (!key) continue
    const elapsed = Math.max(0, currentTime - note.start_time)
    const strength = 0.5 + (Math.max(1, note.velocity) / 127) * 0.5
    drawImpact(ctx, noteCenterX(key, whiteKeyW), playheadY, elapsed, strength, true, currentTime)
  }
}

function drawVerticalPlayhead(state: RenderState) {
  const { ctx, width, height, dark } = state
  const playheadY = height - 1
  ctx.strokeStyle = dark ? '#ffffff' : '#111111'; ctx.lineWidth = 2
  ctx.beginPath(); ctx.moveTo(0, playheadY - 0.5); ctx.lineTo(width, playheadY - 0.5); ctx.stroke()
}

export function drawVertical(state: RenderState) {
  drawVerticalGrid(state)
  drawEmptyState(state)
  drawVerticalNotes(state)
  drawVerticalImpacts(state)
  drawVerticalPlayhead(state)
}

export interface DrawOptions {
  canvas: HTMLCanvasElement | null
  viewport: HTMLElement | null
  horizontal: boolean
  contentWidth: number
  sps: number
  start: number
  notes: PianoRollNote[]
  noteIndex?: NoteIndex
  currentTime: number
  selectedIndex: number | null
  whiteKeyW: number
  noteByPitch: Map<number, PianoKey>
}

function buildRenderState(opts: DrawOptions, ctx: CanvasRenderingContext2D, width: number, height: number): RenderState {
  const dark = document.documentElement.dataset.theme === 'dark'
  const end = opts.start + opts.sps
  const visibleIndices = opts.noteIndex
    ? opts.noteIndex.query(opts.start, end)
    : opts.notes.map((_, index) => index)
  return {
    ctx, width, height, dark, colors: getRenderColors(dark),
    notes: opts.notes, visibleIndices, currentTime: opts.currentTime, selectedIndex: opts.selectedIndex,
    sps: opts.sps, start: opts.start, end,
    whiteKeyW: opts.whiteKeyW, noteByPitch: opts.noteByPitch,
    viewportWidth: opts.viewport?.clientWidth ?? width,
  }
}

export function drawPianoRoll(opts: DrawOptions) {
  const { canvas: element, viewport, horizontal, contentWidth } = opts
  const context = element?.getContext('2d')
  if (!element || !context) return
  const width = horizontal ? (element.clientWidth || (viewport?.clientWidth || 320)) : contentWidth
  const height = element.clientHeight
  if (!width || !height) return
  resizeCanvas(element, context, width, height)
  const state = buildRenderState(opts, context, width, height)
  context.clearRect(0, 0, width, height)
  context.fillStyle = state.colors.background
  context.fillRect(0, 0, width, height)
  if (horizontal) drawHorizontal(state)
  else drawVertical(state)
}
