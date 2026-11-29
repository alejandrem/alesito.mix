<script setup lang="ts">
import { computed, type CSSProperties } from 'vue'
import type { PianoRollNote } from '../../../midi.js'
import { DYNAMICS, FIGURES, NOTE_NAMES } from './noteUtils'
import { useModalDrag } from './useModalDrag'
import { useNoteEditForm, type NoteEditSavePayload } from './useNoteEditForm'

const props = defineProps<{
  open: boolean
  note: PianoRollNote | null
  index: number
  bpm: number
}>()

const emit = defineEmits<{
  close: []
  save: [payload: NoteEditSavePayload]
}>()

const { form, info, onSave } = useNoteEditForm(props, emit)
const { modalPos, drag, beginDrag } = useModalDrag(() => props.open)

const modalStyle = computed<CSSProperties>(() => ({
  transform: `translate(${modalPos.x}px, ${modalPos.y}px)`,
  cursor: drag.active ? 'grabbing' : undefined,
  userSelect: drag.active ? 'none' : undefined,
}))

function isInteractiveTarget(target: HTMLElement | null) {
  return !!target?.closest('select, option, button, input, textarea, a, label')
}

function onModalPointerDown(e: PointerEvent) {
  const target = e.target as HTMLElement | null
  if (isInteractiveTarget(target)) return
  if (e.button === 2) return startRightDrag(e)
  if (e.button === 0 && target?.closest('.nem-header')) {
    e.preventDefault()
    beginDrag(e.clientX, e.clientY)
  }
}

function startRightDrag(e: PointerEvent) {
  e.preventDefault()
  e.stopPropagation()
  beginDrag(e.clientX, e.clientY)
}

function onModalContextMenu(e: MouseEvent) {
  e.preventDefault()
}

function onBackdrop(e: MouseEvent) {
  if (e.target === e.currentTarget) emit('close')
}
</script>

<template>
  <div v-if="open && info" class="nem-backdrop" @mousedown.self="onBackdrop">
    <section
      class="nem-modal"
      role="dialog"
      aria-modal="true"
      aria-label="Editar nota"
      :style="modalStyle"
      @pointerdown="onModalPointerDown"
      @contextmenu="onModalContextMenu"
    >
      <header class="nem-header">
        <div>
          <p class="nem-eyebrow">NOTA SELECCIONADA</p>
          <h2 class="nem-title">Editar nota</h2>
        </div>
        <button class="nem-close" type="button" aria-label="Cerrar" @click="emit('close')">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
        </button>
      </header>

      <div class="nem-body">
        <div class="nem-info">
          <div class="nem-info-row"><span class="nem-k">Nota</span><span class="nem-v">{{ info.name }} <span class="nem-muted">(Pitch: {{ info.pitch }})</span></span></div>
          <div class="nem-info-row"><span class="nem-k">Octava</span><span class="nem-v">{{ info.octave }}</span></div>
          <div class="nem-info-row"><span class="nem-k">Inicio</span><span class="nem-v">{{ info.start.toFixed(3) }} s</span></div>
          <div class="nem-info-row"><span class="nem-k">Fin</span><span class="nem-v">{{ info.end.toFixed(3) }} s</span></div>
          <div class="nem-info-row"><span class="nem-k">Duración</span><span class="nem-v">{{ info.duration.toFixed(3) }} s</span></div>
          <div class="nem-info-row"><span class="nem-k">Dinámica</span><span class="nem-v">{{ info.dynamic }} <span class="nem-muted">(Velocidad: {{ info.velocity }})</span></span></div>
        </div>

        <div class="nem-edit">
          <p class="nem-section">MODO EDICIÓN</p>

          <label class="nem-field">
            <span class="nem-label">Dinámica</span>
            <div class="nem-select-wrap">
              <select v-model="form.dynamic" class="nem-select">
                <option v-for="d in DYNAMICS" :key="d" :value="d">{{ d }}</option>
              </select>
            </div>
          </label>

          <label class="nem-field">
            <span class="nem-label">Figura</span>
            <div class="nem-select-wrap">
              <select v-model="form.figure" class="nem-select">
                <option v-for="f in FIGURES" :key="f" :value="f">{{ f }}</option>
              </select>
            </div>
          </label>

          <div class="nem-field nem-field-move">
            <span class="nem-label">Mover a</span>
            <div class="nem-move">
              <div class="nem-select-wrap">
                <select v-model="form.noteName" class="nem-select">
                  <option v-for="n in NOTE_NAMES" :key="n" :value="n">{{ n }}</option>
                </select>
              </div>
              <div class="nem-select-wrap">
                <select v-model.number="form.octave" class="nem-select">
                  <option v-for="o in 9" :key="o" :value="o - 1">{{ o - 1 }}</option>
                </select>
              </div>
            </div>
          </div>

          <fieldset class="nem-sisters">
            <legend class="nem-label nem-legend">Aplicar cambios a</legend>
            <label class="nem-radio">
              <input type="radio" name="nem-scope" :checked="!form.applyToSisters" @change="form.applyToSisters = false" />
              <span class="nem-radio-ui" aria-hidden="true"></span>
              <span>Solo esta nota</span>
            </label>
            <label class="nem-radio">
              <input type="radio" name="nem-scope" :checked="form.applyToSisters" @change="form.applyToSisters = true" />
              <span class="nem-radio-ui" aria-hidden="true"></span>
              <span>Todas las hermanas (mismo pitch)</span>
            </label>
          </fieldset>
        </div>
      </div>

      <footer class="nem-footer">
        <button class="nem-btn nem-btn-ghost" type="button" @click="emit('close')">Cancelar</button>
        <button class="nem-btn nem-btn-solid" type="button" @click="onSave">Guardar cambios</button>
      </footer>
    </section>
  </div>
</template>

<style scoped>
.nem-backdrop {
  position: fixed;
  inset: 0;
  z-index: 1200;
  display: grid;
  place-items: center;
  padding: 16px;
  background: color-mix(in srgb, var(--color-bg) 18%, transparent);
}
.nem-modal {
  width: min(420px, 100%);
  color: var(--color-text);
  background: color-mix(in srgb, var(--color-bg-elevated) 96%, transparent);
  border: 1px solid var(--color-border);
  box-shadow: 0 12px 40px var(--color-shadow-soft);
  overflow: hidden;
}
.nem-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 14px 16px 12px;
  border-bottom: 1px solid var(--color-border);
}
.nem-eyebrow {
  margin: 0 0 4px;
  font-family: var(--mono);
  font-size: 9px;
  font-weight: 500;
  letter-spacing: 0.12em;
  color: var(--color-text-dim);
}
.nem-title {
  margin: 0;
  font-family: var(--display);
  font-size: 24px;
  line-height: 1;
  font-weight: 400;
  letter-spacing: -0.02em;
  color: var(--color-text-strong);
}
.nem-close {
  display: inline-grid;
  place-items: center;
  width: 28px;
  height: 28px;
  padding: 0;
  color: var(--color-text-muted);
  background: transparent;
  border: 1px solid var(--color-border);
  cursor: pointer;
  transition: color 140ms ease, border-color 140ms ease, background 140ms ease;
}
.nem-close:hover { color: var(--color-text-strong); border-color: var(--color-border-inverse); background: var(--color-bg-muted); }
.nem-close svg { width: 14px; height: 14px; stroke: currentColor; stroke-width: 1.8; fill: none; stroke-linecap: round; }
.nem-body { padding: 12px 16px 14px; }
.nem-info {
  display: grid;
  gap: 0;
  border: 1px solid var(--color-border);
  background: color-mix(in srgb, var(--color-bg-subtle) 72%, transparent);
}
.nem-info-row {
  display: grid;
  grid-template-columns: 112px minmax(0, 1fr);
  gap: 8px;
  padding: 7px 10px;
  border-bottom: 1px solid var(--color-border-soft);
}
.nem-info-row:last-child { border-bottom: 0; }
.nem-k {
  font-family: var(--mono);
  font-size: 10px;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--color-text-dim);
}
.nem-v { font-size: 12px; color: var(--color-text-strong); }
.nem-muted { color: var(--color-text-muted); }
.nem-edit { margin-top: 14px; }
.nem-section {
  margin: 0 0 10px;
  font-family: var(--mono);
  font-size: 9px;
  font-weight: 500;
  letter-spacing: 0.14em;
  color: var(--color-text-dim);
}
.nem-field {
  display: grid;
  grid-template-columns: 112px minmax(0, 1fr);
  gap: 8px;
  align-items: center;
  margin-bottom: 8px;
}
.nem-field-move { align-items: start; }
.nem-label, .nem-legend {
  font-size: 12px;
  color: var(--color-text-secondary);
}
.nem-select-wrap { position: relative; }
.nem-select-wrap::after {
  content: '';
  position: absolute;
  right: 14px;
  top: 50%;
  width: 8px;
  height: 8px;
  margin-top: -6px;
  border-right: 1.5px solid var(--color-text-muted);
  border-bottom: 1.5px solid var(--color-text-muted);
  transform: rotate(45deg);
  pointer-events: none;
}
.nem-select {
  width: 100%;
  appearance: none;
  padding: 7px 30px 7px 10px;
  font: inherit;
  font-size: 12px;
  color: var(--color-text);
  background: color-mix(in srgb, var(--color-bg) 84%, transparent);
  border: 1px solid var(--color-border-strong);
  outline: none;
  transition: border-color 140ms ease, background 140ms ease;
}
.nem-select:hover { border-color: var(--color-border-inverse); }
.nem-select:focus { border-color: var(--color-border-focus); background: var(--color-bg); }
.nem-move { display: grid; gap: 6px; }
.nem-sisters {
  margin: 12px 0 0;
  padding: 10px 0 0;
  border: 0;
  border-top: 1px solid var(--color-border);
  min-width: 0;
}
.nem-legend { padding: 0; margin-bottom: 8px; }
.nem-radio {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 0 0 6px;
  font-size: 12px;
  color: var(--color-text-secondary);
  cursor: pointer;
}
.nem-radio:last-child { margin-bottom: 0; }
.nem-radio input {
  position: absolute;
  opacity: 0;
  width: 1px;
  height: 1px;
}
.nem-radio-ui {
  width: 16px;
  height: 16px;
  border: 1px solid var(--color-border-mid);
  border-radius: 50%;
  background: var(--color-bg);
  box-shadow: inset 0 0 0 4px var(--color-bg);
  transition: border-color 140ms ease, background 140ms ease;
}
.nem-radio input:checked + .nem-radio-ui {
  background: var(--color-accent);
  border-color: var(--color-accent);
}
.nem-radio input:focus-visible + .nem-radio-ui {
  outline: 2px solid var(--color-border-focus);
  outline-offset: 2px;
}
.nem-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 16px 14px;
  border-top: 1px solid var(--color-border);
  background: color-mix(in srgb, var(--color-bg-subtle) 55%, transparent);
}
.nem-btn {
  min-height: 34px;
  padding: 0 12px;
  font: inherit;
  font-family: var(--mono);
  font-size: 11px;
  font-weight: 500;
  letter-spacing: 0.02em;
  cursor: pointer;
  border: 1px solid var(--color-border-inverse);
  transition: background 140ms ease, color 140ms ease, border-color 140ms ease;
}
.nem-btn-ghost {
  color: var(--color-text);
  background: transparent;
}
.nem-btn-ghost:hover { background: var(--color-bg-muted); }
.nem-btn-solid {
  color: var(--color-accent-contrast);
  background: var(--color-bg-inverse);
}
.nem-btn-solid:hover { background: var(--color-bg-inverse-hover); border-color: var(--color-bg-inverse-hover); }
@media (max-width: 640px) {
  .nem-backdrop { padding: 12px; align-items: end; }
  .nem-modal { width: 100%; max-height: calc(100dvh - 24px); overflow: auto; }
  .nem-header, .nem-body, .nem-footer { padding-left: 16px; padding-right: 16px; }
  .nem-info-row, .nem-field { grid-template-columns: 1fr; gap: 6px; }
  .nem-footer { flex-direction: column-reverse; }
  .nem-btn { width: 100%; }
}
</style>
