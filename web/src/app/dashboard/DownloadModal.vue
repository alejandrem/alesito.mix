<script setup lang="ts">
import { computed, ref, watch } from 'vue'

export type DownloadFormat = 'midi' | 'wav' | 'mp3'

const props = defineProps<{
  open: boolean
  defaultName: string
  busy?: boolean
}>()

const emit = defineEmits<{
  close: []
  confirm: [payload: { format: DownloadFormat; filename: string }]
}>()

const format = ref<DownloadFormat>('midi')
const baseName = ref('')

watch(
  () => props.open,
  (open) => {
    if (!open) return
    format.value = 'midi'
    baseName.value = props.defaultName.replace(/\.[^.]+$/, '') || 'alesito-mix'
  },
)

const extension = computed(() => (format.value === 'midi' ? 'mid' : format.value))
const filename = computed(() => `${baseName.value || 'alesito-mix'}.${extension.value}`)

function onBackdrop(e: MouseEvent) {
  if (e.target === e.currentTarget && !props.busy) emit('close')
}

function onConfirm() {
  if (props.busy) return
  emit('confirm', { format: format.value, filename: filename.value })
}
</script>

<template>
  <div v-if="open" class="dm-backdrop" @mousedown.self="onBackdrop">
    <section class="dm-modal" role="dialog" aria-modal="true" aria-label="Descargar archivo">
      <header class="dm-header">
        <div>
          <p class="dm-eyebrow">DESCARGA</p>
          <h2 class="dm-title">Descargar archivo</h2>
        </div>
        <button class="dm-close" type="button" aria-label="Cerrar" :disabled="busy" @click="emit('close')">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
        </button>
      </header>

      <div class="dm-body">
        <label class="dm-field">
          <span class="dm-label">Formato</span>
          <div class="dm-options" role="radiogroup" aria-label="Formato de descarga">
            <label class="dm-option"><input v-model="format" type="radio" name="download-format" value="midi" /> MIDI (.mid)</label>
            <label class="dm-option"><input v-model="format" type="radio" name="download-format" value="wav" /> WAV (.wav)</label>
            <label class="dm-option"><input v-model="format" type="radio" name="download-format" value="mp3" /> MP3 (.mp3)</label>
          </div>
        </label>

        <label class="dm-field">
          <span class="dm-label">Nombre</span>
          <input v-model="baseName" class="dm-input" type="text" :disabled="busy" />
          <span class="dm-hint">Se guardará como <strong>{{ filename }}</strong></span>
        </label>
      </div>

      <footer class="dm-footer">
        <button class="dm-btn" type="button" :disabled="busy" @click="emit('close')">Cancelar</button>
        <button class="dm-btn dm-btn-primary" type="button" :disabled="busy" @click="onConfirm">{{ busy ? 'Preparando...' : 'Descargar' }}</button>
      </footer>
    </section>
  </div>
</template>

<style scoped>
.dm-backdrop { position: fixed; inset: 0; background: rgba(0,0,0,.35); display: grid; place-items: center; padding: 20px; z-index: 80; }
.dm-modal { width: min(100%, 440px); background: var(--bg, #fff); color: var(--fg, #111); border: 1px solid var(--border, #d9d9d9); box-shadow: 0 20px 60px rgba(0,0,0,.18); }
.dm-header, .dm-footer { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 16px 18px; border-bottom: 1px solid var(--border, #e5e5e5); }
.dm-footer { border-bottom: 0; border-top: 1px solid var(--border, #e5e5e5); justify-content: flex-end; }
.dm-eyebrow { margin: 0; font-size: 11px; letter-spacing: .08em; opacity: .7; }
.dm-title { margin: 2px 0 0; font-size: 20px; }
.dm-close { width: 34px; height: 34px; border: 1px solid var(--border, #d9d9d9); background: transparent; color: inherit; cursor: pointer; }
.dm-close svg { width: 18px; height: 18px; stroke: currentColor; stroke-width: 1.8; fill: none; }
.dm-body { padding: 18px; display: grid; gap: 16px; }
.dm-field { display: grid; gap: 8px; }
.dm-label { font-size: 12px; font-weight: 600; letter-spacing: .03em; }
.dm-options { display: grid; gap: 8px; }
.dm-option { display: flex; gap: 8px; align-items: center; font-size: 14px; }
.dm-input { width: 100%; padding: 10px 12px; border: 1px solid var(--border, #d9d9d9); background: transparent; color: inherit; font: inherit; }
.dm-hint { font-size: 12px; opacity: .75; }
.dm-btn { padding: 10px 14px; border: 1px solid var(--border, #d9d9d9); background: transparent; color: inherit; cursor: pointer; font: inherit; }
.dm-btn-primary { background: var(--fg, #111); color: var(--bg, #fff); border-color: var(--fg, #111); }
.dm-btn:disabled, .dm-close:disabled, .dm-input:disabled { opacity: .55; cursor: not-allowed; }
</style>
