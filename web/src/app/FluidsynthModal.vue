<script setup lang="ts">
import { ref, watch } from 'vue'

export interface FluidsynthStatus {
  installed: boolean
  path: string | null
  source: string
  message: string
}

const props = defineProps<{
  open: boolean
  status: FluidsynthStatus | null
  busy?: boolean
  actionError?: string
}>()

const emit = defineEmits<{
  close: []
  download: []
  openPage: []
  pickPath: []
  setPath: [path: string]
  recheck: []
}>()

const manualPath = ref('')

watch(
  () => props.open,
  (open) => {
    if (open) manualPath.value = props.status?.path ?? ''
  },
)

function submitManualPath() {
  const value = manualPath.value.trim()
  if (value) emit('setPath', value)
}
</script>

<template>
  <div v-if="open" class="fs-backdrop">
    <section class="fs-modal" role="dialog" aria-modal="true" aria-label="FluidSynth">
      <header class="fs-header">
        <div>
          <p class="fs-eyebrow">DEPENDENCIA DE ESCRITORIO</p>
          <h2 class="fs-title">FluidSynth</h2>
        </div>
        <button class="fs-close" type="button" aria-label="Cerrar" :disabled="busy" @click="emit('close')">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
        </button>
      </header>

      <div class="fs-body">
        <p class="fs-status" :class="status?.installed ? 'is-ok' : 'is-missing'">
          {{ status?.installed ? 'FluidSynth está instalado.' : 'No se detectó FluidSynth en tu sistema.' }}
        </p>
        <p class="fs-copy">
          FluidSynth se usa para renderizar MIDI a audio. Sin él, no podrás generar o descargar WAV/MP3 en la versión de escritorio.
        </p>
        <p v-if="status?.path" class="fs-path">Ruta detectada: <code>{{ status.path }}</code></p>
        <p v-if="status?.message" class="fs-copy">{{ status.message }}</p>
        <p v-if="actionError" class="fs-error" role="alert">{{ actionError }}</p>

        <div class="fs-actions">
          <button class="fs-btn fs-btn-primary" type="button" :disabled="busy" @click="emit('download')">
            {{ busy ? 'Descargando…' : 'Descargar' }}
          </button>
          <button class="fs-btn" type="button" :disabled="busy" @click="emit('openPage')">Abrir página de descarga</button>
          <button class="fs-btn" type="button" :disabled="busy" @click="emit('recheck')">Volver a detectar</button>
        </div>

        <div class="fs-manual">
          <label class="fs-label" for="fluidsynth-path">¿Ya lo tienes instalado? Indica la ruta del ejecutable</label>
          <div class="fs-manual-row">
            <input id="fluidsynth-path" v-model="manualPath" class="fs-input" type="text" placeholder="C:\ruta\a\fluidsynth.exe" :disabled="busy" />
            <button class="fs-btn" type="button" :disabled="busy" @click="emit('pickPath')">Buscar…</button>
          </div>
          <button class="fs-btn" type="button" :disabled="busy || !manualPath.trim()" @click="submitManualPath">Usar esta ruta</button>
        </div>
      </div>

      <footer class="fs-footer">
        <button class="fs-btn" type="button" :disabled="busy" @click="emit('close')">Cerrar</button>
      </footer>
    </section>
  </div>
</template>

<style scoped>
.fs-backdrop { position: fixed; inset: 0; background: rgba(0,0,0,.45); display: grid; place-items: center; padding: 20px; z-index: 1100; }
.fs-modal { width: min(100%, 560px); background: var(--bg, #fff); color: var(--fg, #111); border: 1px solid var(--border, #d9d9d9); box-shadow: 0 20px 60px rgba(0,0,0,.2); }
.fs-header, .fs-footer { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 16px 18px; border-bottom: 1px solid var(--border, #e5e5e5); }
.fs-footer { border-bottom: 0; border-top: 1px solid var(--border, #e5e5e5); justify-content: flex-end; }
.fs-eyebrow { margin: 0; font-size: 11px; letter-spacing: .08em; opacity: .7; }
.fs-title { margin: 2px 0 0; font-size: 20px; }
.fs-close { width: 34px; height: 34px; border: 1px solid var(--border, #d9d9d9); background: transparent; color: inherit; cursor: pointer; }
.fs-close svg { width: 18px; height: 18px; stroke: currentColor; stroke-width: 1.8; fill: none; }
.fs-body { padding: 18px; display: grid; gap: 12px; }
.fs-status { margin: 0; font-weight: 700; }
.fs-status.is-ok { color: #2d8a57; }
.fs-status.is-missing { color: #c44; }
.fs-copy { margin: 0; font-size: 13px; opacity: .9; }
.fs-path { margin: 0; font-size: 12px; word-break: break-all; }
.fs-path code { user-select: all; }
.fs-error { margin: 0; font-size: 12px; color: #c44; white-space: pre-wrap; }
.fs-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.fs-manual { display: grid; gap: 8px; padding-top: 8px; border-top: 1px solid var(--border, #e5e5e5); }
.fs-label { font-size: 12px; font-weight: 600; }
.fs-manual-row { display: flex; gap: 8px; }
.fs-input { flex: 1; min-width: 0; padding: 10px 12px; border: 1px solid var(--border, #d9d9d9); background: transparent; color: inherit; font: inherit; }
.fs-btn { padding: 10px 14px; border: 1px solid var(--border, #d9d9d9); background: transparent; color: inherit; cursor: pointer; font: inherit; }
.fs-btn-primary { background: var(--fg, #111); color: var(--bg, #fff); border-color: var(--fg, #111); }
.fs-btn:disabled, .fs-close:disabled, .fs-input:disabled { opacity: .55; cursor: not-allowed; }
</style>
