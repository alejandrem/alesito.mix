import { onBeforeUnmount } from 'vue'
import { getMidiFile } from '../../api/client'
import { useJobProgress } from '../../composables/useJobProgress'
import type { PianoRollNote } from '../../midi.js'
import { useTranscriptionStore } from '../../stores/transcription'
import { createAudioFlow } from './transcription-flow/audio-flow'
import { createMidiFlow } from './transcription-flow/midi-flow'
import { createPersistence } from './transcription-flow/persistence'
import { MAX_AUDIO_DURATION_SECONDS, MAX_FILE_SIZE, readAudioDuration } from './transcription-flow/utils'

export function useTranscriptionFlow(options: { onBeforeNewFile: () => void }) {
  const store = useTranscriptionStore()
  const { progress: jobProgress, waitForDone } = useJobProgress()
  let activeRequest: AbortController | null = null
  let fileSelectionId = 0

  const persistence = createPersistence(store as any)
  const ctx = {
    store,
    waitForDone,
    getSelectionId: () => fileSelectionId,
    nextSelectionId: () => ++fileSelectionId,
    clearActiveRequest,
    setActive: (c: AbortController | null) => { activeRequest = c },
    getActive: () => activeRequest,
    saveVersion: persistence.saveVersion,
    nextVersionLabel: persistence.nextVersionLabel,
  }
  const midiFlow = createMidiFlow(ctx)
  const audioFlow = createAudioFlow(ctx)

  function clearActiveRequest() {
    activeRequest?.abort()
    activeRequest = null
  }

  function prepareForNewFile(file: File) {
    const selectionId = ++fileSelectionId
    clearActiveRequest()
    options.onBeforeNewFile()
    store.clearFileState()
    persistence.resetVersionCount()
    store.selectedFile = file
    store.statusMessage = 'Carga un archivo MIDI o MP3 para empezar.'
    return selectionId
  }

  async function handleFileSelection(file: File) {
    const selectionId = prepareForNewFile(file)
    if (file.size > MAX_FILE_SIZE) return rejectFile('El archivo supera el límite de 100 MB.')
    const ext = file.name.split('.').pop()?.toLowerCase() ?? ''
    if (ext === 'mid' || ext === 'midi') return midiFlow.handleMidiFile(file, selectionId)
    if (!isAudioFile(ext, file.type)) return rejectFile('Formato no compatible. Usa audio (MP3, WAV, FLAC, OGG, M4A, AAC) o MIDI (.mid, .midi).', 'Formato no compatible.')
    await handleAudioSelection(file, selectionId)
  }

  function isAudioFile(ext: string, type: string) {
    return new Set(['mp3', 'wav', 'flac', 'ogg', 'm4a', 'aac']).has(ext) || type.startsWith('audio/')
  }

  function rejectFile(error: string, status = 'No se pudo abrir el archivo.') {
    store.errorMessage = error
    store.statusMessage = status
  }

  async function handleAudioSelection(file: File, selectionId: number) {
    store.statusMessage = 'Comprobando duración del audio…'
    const duration = await readAudioDuration(file)
    if (selectionId !== fileSelectionId) return
    if (duration !== null && duration > MAX_AUDIO_DURATION_SECONDS) {
      return rejectFile('El audio supera el límite de 12 minutos.')
    }
    await audioFlow.handleAudioFile(file, selectionId)
  }

  async function downloadMidi() {
    if (!store.selectedFile) return
    try {
      const file = await resolveDownloadFile()
      if (!file) return
      triggerDownload(file, store.selectedFile.name.replace(/\.[^.]+$/, '') + '.mid')
    } catch (error) {
      store.errorMessage = error instanceof Error ? error.message : 'No se pudo descargar el MIDI.'
    }
  }

  async function resolveDownloadFile(): Promise<File | Blob | null> {
    if (store.fileKind === 'midi') return store.selectedFile
    if (store.jobId) return getMidiFile(store.jobId)
    return null
  }

  function triggerDownload(file: Blob, filename: string) {
    const url = URL.createObjectURL(file)
    const link = document.createElement('a')
    link.href = url
    link.download = filename
    link.click()
    window.setTimeout(() => URL.revokeObjectURL(url), 1000)
  }

  onBeforeUnmount(clearActiveRequest)

  return {
    jobProgress,
    handleFileSelection,
    applySettings: audioFlow.applySettings,
    downloadMidi,
    persistNotes: (notes: PianoRollNote[], opts?: { preserveTime?: number }) =>
      audioFlow.persistNotes(notes, opts),
    cancelActiveRequest: clearActiveRequest,
  }
}
