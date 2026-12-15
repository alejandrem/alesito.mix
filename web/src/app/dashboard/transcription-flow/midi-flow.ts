import { parseMidi } from '../../../midi.js'
import type { PianoRollNote } from '../../../midi.js'

export type MidiFlowCtx = {
  store: any
  getSelectionId: () => number
  setActive: (c: AbortController | null) => void
  getActive: () => AbortController | null
  saveVersion: (label: string) => Promise<void>
}

export function createMidiFlow(ctx: MidiFlowCtx) {
  const { store } = ctx

  async function handleMidiFile(file: File, selectionId: number) {
    store.fileKind = 'midi'
    const controller = new AbortController()
    ctx.setActive(controller)
    store.processing = true
    store.statusMessage = 'Leyendo el archivo MIDI…'
    try {
      await loadMidi(file, selectionId)
    } catch (error) {
      handleMidiError(error, selectionId, controller)
    } finally {
      finish(controller, selectionId)
    }
  }

  async function loadMidi(file: File, selectionId: number) {
    const parsed = parseMidi(await file.arrayBuffer())
    if (selectionId !== ctx.getSelectionId()) return
    if (parsed.notes.length === 0) throw new Error('El archivo MIDI no contiene notas.')
    applyParsed(parsed.notes, parsed.duration_seconds, parsed.bpm || 120)
    // Modo rápido: no se renderiza el WAV al cargar el MIDI. El audio se
    // genera bajo demanda al reproducir o descargar WAV/MP3.
    store.statusMessage = `MIDI listo · ${store.notes.length} notas`
    await ctx.saveVersion('Inicial')
  }

  function applyParsed(notes: PianoRollNote[], duration: number, bpm: number) {
    store.notes = notes
    store.durationSeconds = duration
    store.bpm = bpm
  }

  function handleMidiError(error: unknown, selectionId: number, controller: AbortController) {
    if (selectionId !== ctx.getSelectionId() || controller.signal.aborted) return
    const message = error instanceof Error ? error.message : 'No se pudo procesar el MIDI.'
    if (store.notes.length > 0) {
      store.warningMessage = message
      store.statusMessage = 'MIDI listo · audio no disponible'
      return
    }
    store.fileKind = null
    store.errorMessage = message
    store.statusMessage = 'No se pudo abrir el archivo.'
  }

  function finish(controller: AbortController, selectionId: number) {
    if (ctx.getActive() === controller) ctx.setActive(null)
    if (selectionId === ctx.getSelectionId() && !controller.signal.aborted) store.processing = false
  }

  return { handleMidiFile }
}
