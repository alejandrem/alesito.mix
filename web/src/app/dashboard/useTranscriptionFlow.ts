import { onBeforeUnmount } from 'vue'
import { getJobAudio, getMidiFile, renderMidi } from '../../api/client'
import { saveBlob, wavBlobToMp3Blob, type DownloadFormat } from './downloadFile'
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

  async function downloadFileAs(format: DownloadFormat, filename: string): Promise<boolean> {
    if (!store.selectedFile) return false
    const controller = new AbortController()
    try {
      const blob = await resolveDownloadBlob(format, controller.signal)
      if (!blob) throw new Error('No hay archivo disponible para descargar.')
      await saveBlob(blob, filename, format)
      return true
    } catch (error) {
      if (controller.signal.aborted) return false
      store.errorMessage = error instanceof Error ? error.message : 'No se pudo descargar el archivo.'
      return false
    }
  }

  async function resolveDownloadBlob(format: DownloadFormat, signal: AbortSignal): Promise<Blob | null> {
    if (format === 'midi') return resolveMidiBlob()
    const wav = await resolveWavBlob(signal)
    if (!wav) return null
    if (format === 'wav') return wav
    return wavBlobToMp3Blob(wav)
  }

  async function resolveMidiBlob(): Promise<Blob | null> {
    if (store.fileKind === 'midi') return store.selectedFile
    if (store.jobId) return getMidiFile(store.jobId)
    return null
  }

  async function resolveWavBlob(signal: AbortSignal): Promise<Blob | null> {
    if (store.jobId) return getJobAudio(store.jobId, signal)
    if (store.fileKind === 'midi' && store.selectedFile) return renderMidi(store.selectedFile, signal)
    return null
  }

  onBeforeUnmount(clearActiveRequest)

  return {
    jobProgress,
    handleFileSelection,
    applySettings: audioFlow.applySettings,
    downloadFileAs,
    persistNotes: (notes: PianoRollNote[], opts?: { preserveTime?: number }) =>
      audioFlow.persistNotes(notes, opts),
    cancelActiveRequest: clearActiveRequest,
  }
}
