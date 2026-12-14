import { getJob, getJobAudio, getNotes, retranscribeJob, submitAudio, updateNotes } from '../../../api/client'
import type { PianoRollNote } from '../../../midi.js'
import { currentTranscribeOptions, estimateBpm } from './utils'

export type AudioFlowCtx = {
  store: any
  waitForDone: (id: string, signal: AbortSignal) => Promise<unknown>
  getSelectionId: () => number
  nextSelectionId: () => number
  clearActiveRequest: () => void
  setActive: (c: AbortController | null) => void
  getActive: () => AbortController | null
  saveVersion: (label: string) => Promise<void>
  nextVersionLabel: () => string
}

export function createAudioFlow(ctx: AudioFlowCtx) {
  const { store } = ctx

  function begin(controller: AbortController, msg: string) {
    ctx.setActive(controller)
    store.processing = true
    store.statusMessage = msg
  }

  function finish(controller: AbortController, selectionId: number) {
    if (ctx.getActive() === controller) ctx.setActive(null)
    if (selectionId === ctx.getSelectionId() && !controller.signal.aborted) store.processing = false
  }

  async function handleAudioFile(file: File, selectionId: number) {
    store.fileKind = 'audio'
    const controller = new AbortController()
    begin(controller, 'Enviando audio al motor Basic Pitch…')
    try {
      const id = await submitAudio(file, controller.signal, currentTranscribeOptions(store))
      store.jobId = id
      store.status = 'queued'
      store.statusMessage = 'Transcribiendo notas…'
      await loadResult(id, selectionId, controller, 'Inicial')
    } catch (error) {
      onAudioError(error, controller, 'No se pudo transcribir el audio.', 'No se pudo completar la transcripción.')
    } finally {
      finish(controller, selectionId)
    }
  }

  async function loadResult(id: string, sel: number, ctl: AbortController, label: string) {
    await ctx.waitForDone(id, ctl.signal)
    const job = await getJob(id, ctl.signal)
    store.notes = await getNotes(id, ctl.signal)
    syncDuration(job.duration_seconds)
    store.warningMessage = job.error || ''
    store.status = job.status
    store.markAppliedSettings()
    if (store.fileKind === 'audio') store.bpm = estimateBpm(store.notes)
    if (!job.error) await tryRenderAudio(id, sel, ctl)
    if (sel === ctx.getSelectionId()) await finalizeReady(label)
  }

  function syncDuration(jobDuration: number | null | undefined) {
    let max = Math.max(jobDuration || 0, 0)
    for (const note of store.notes as PianoRollNote[]) {
      if (note.end_time > max) max = note.end_time
    }
    store.durationSeconds = max
  }

  async function tryRenderAudio(id: string, sel: number, ctl: AbortController) {
    store.statusMessage = 'Generando sonido con el backend Rust…'
    try {
      const renderedAudio = await getJobAudio(id, ctl.signal)
      if (sel !== ctx.getSelectionId()) return
      store.revokeAudioSource()
      store.audioSource = URL.createObjectURL(renderedAudio)
    } catch (error) {
      if (ctl.signal.aborted) throw error
      store.warningMessage = error instanceof Error ? error.message : 'No se pudo cargar el audio renderizado.'
    }
  }

  async function finalizeReady(label: string) {
    store.statusMessage = store.audioSource
      ? `Transcripción lista · ${store.notes.length} notas`
      : 'Transcripción lista · audio no disponible'
    await ctx.saveVersion(label)
  }

  function onAudioError(error: unknown, ctl: AbortController, errMsg: string, statusMsg: string) {
    if (ctl.signal.aborted) return
    store.status = 'failed'
    store.errorMessage = error instanceof Error ? error.message : errMsg
    store.statusMessage = statusMsg
  }

  async function applySettings() {
    if (!store.selectedFile) return
    if (store.fileKind === 'midi') {
      store.statusMessage = 'Los ajustes de transcripción aplican a audio.'
      return
    }
    const controller = new AbortController()
    ctx.clearActiveRequest()
    ctx.setActive(controller)
    store.processing = true
    store.errorMessage = ''
    store.warningMessage = ''
    store.statusMessage = 'Aplicando ajustes y re-transcribiendo…'
    const selectionId = ctx.nextSelectionId()
    try {
      const id = await resolveRetranscribeId(controller)
      store.status = 'queued'
      await loadResult(id, selectionId, controller, 'Ajustes aplicados')
    } catch (error) {
      onAudioError(error, controller, 'No se pudo aplicar los ajustes.', 'No se pudo completar la transcripción.')
    } finally {
      finish(controller, selectionId)
    }
  }

  async function resolveRetranscribeId(controller: AbortController): Promise<string> {
    const opts = currentTranscribeOptions(store)
    if (store.jobId) {
      try {
        await retranscribeJob(store.jobId, opts, controller.signal)
        return store.jobId
      } catch (error) {
        if (controller.signal.aborted) throw error
      }
    }
    const id = await submitAudio(store.selectedFile, controller.signal, opts)
    store.jobId = id
    return id
  }

  async function persistNotes(nextNotes: PianoRollNote[], opts?: { preserveTime?: number }) {
    store.notes = nextNotes
    syncDuration(0)
    if (!store.jobId) return
    const controller = new AbortController()
    ctx.clearActiveRequest()
    ctx.setActive(controller)
    store.processing = true
    store.errorMessage = ''
    try {
      await saveEditedNotes(nextNotes, controller, opts)
    } catch (error) {
      if (!controller.signal.aborted) {
        store.errorMessage = error instanceof Error ? error.message : 'No se pudieron guardar las notas.'
      }
    } finally {
      if (ctx.getActive() === controller) ctx.setActive(null)
      if (!controller.signal.aborted) store.processing = false
    }
  }

  async function saveEditedNotes(notes: PianoRollNote[], ctl: AbortController, opts?: { preserveTime?: number }) {
    const saved = await updateNotes(store.jobId, notes, ctl.signal)
    if (ctl.signal.aborted) return
    store.notes = saved
    syncDuration(0)
    const rendered = await getJobAudio(store.jobId, ctl.signal)
    if (ctl.signal.aborted) return
    store.revokeAudioSource()
    store.audioSource = URL.createObjectURL(rendered)
    if (opts?.preserveTime != null) store.currentTime = opts.preserveTime
    await ctx.saveVersion(ctx.nextVersionLabel())
  }

  return { handleAudioFile, applySettings, persistNotes }
}
