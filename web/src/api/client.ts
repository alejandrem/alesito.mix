import axios from 'axios'
import type { PianoRollNote } from '../midi.js'
import { useNotificationsStore } from '../stores/notifications'

export interface TranscriptionJob {
  id: string
  status: 'queued' | 'running' | 'done' | 'failed'
  notes_count: number | null
  duration_seconds: number | null
  error: string | null
}

type TauriInternals = {
  invoke: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>
}

function tauriInternals(): TauriInternals | null {
  if (typeof window === 'undefined') return null
  return (window as unknown as { __TAURI_INTERNALS__?: TauriInternals }).__TAURI_INTERNALS__ ?? null
}

let resolvedApiBase: string | null = null
let resolvingApiBase: Promise<string> | null = null

function normalizeBase(url: string): string {
  return url.replace(/\/$/, '')
}

async function resolveApiBase(): Promise<string> {
  if (resolvedApiBase) return resolvedApiBase
  if (resolvingApiBase) return resolvingApiBase

  resolvingApiBase = (async () => {
    const configured = import.meta.env.VITE_API_BASE_URL
    if (configured) return normalizeBase(configured)

    const internals = tauriInternals()
    if (internals) {
      const injected = (window as unknown as { __ALESITO_BACKEND_URL__?: string }).__ALESITO_BACKEND_URL__
      if (typeof injected === 'string' && injected) return normalizeBase(injected)
      try {
        const fromTauri = await internals.invoke<string | null>('backend_url')
        if (typeof fromTauri === 'string' && fromTauri) return normalizeBase(fromTauri)
      } catch {
        // El backend puede no haber publicado el puerto todavía; se reintenta en la próxima request.
      }
      return 'http://127.0.0.1:3000'
    }

    return '/api'
  })()

  try {
    const base = await resolvingApiBase
    // En Tauri no cacheamos el fallback: el puerto dinámico puede llegar después.
    if (!tauriInternals() || base !== 'http://127.0.0.1:3000') {
      resolvedApiBase = base
    }
    return base
  } finally {
    resolvingApiBase = null
  }
}

export function getApiBase(): string {
  if (resolvedApiBase) return resolvedApiBase
  const configured = import.meta.env.VITE_API_BASE_URL
  if (configured) return normalizeBase(configured)
  const injected = typeof window !== 'undefined'
    ? (window as unknown as { __ALESITO_BACKEND_URL__?: string }).__ALESITO_BACKEND_URL__
    : undefined
  if (typeof injected === 'string' && injected) {
    resolvedApiBase = normalizeBase(injected)
    return resolvedApiBase
  }
  return tauriInternals() ? 'http://127.0.0.1:3000' : '/api'
}

export const http = axios.create()

http.interceptors.request.use(async (config) => {
  config.baseURL = await resolveApiBase()
  return config
})

export interface HealthStatus {
  status: string
  service: string
  model_loaded: boolean
  startup_error: string | null
}

export async function getHealth(signal?: AbortSignal): Promise<HealthStatus> {
  const { data } = await http.get<HealthStatus>('/health', { signal, timeout: 4000 })
  // Evita dar por bueno otro servicio que casualmente ocupe el puerto 3000.
  if (!data || data.service !== 'alesito-backend') {
    throw new Error('respuesta de health inválida')
  }
  return data
}

function pushNotification(title: string, message: string, tone: 'error' | 'warning' | 'info' | 'success' = 'error', extra?: { detail?: string; errorId?: string }) {
  try {
    useNotificationsStore().push({ tone, title, message, detail: extra?.detail, errorId: extra?.errorId })
  } catch {
    // Pinia puede no estar activa en tests aislados.
  }
}

function errorMessage(err: unknown, fallback: string, title = fallback): string {
  if (axios.isAxiosError(err)) {
    const data = err.response?.data as { error?: string; message?: string; detail?: string; error_id?: string } | undefined
    const message = data?.error || data?.message || `${fallback} (${err.response?.status ?? 'red'})`
    pushNotification(title, message, 'error', { detail: data?.detail, errorId: data?.error_id })
    return message
  }
  const message = err instanceof Error ? err.message : fallback
  pushNotification(title, message, 'error')
  return message
}

export interface TranscribeOptions {
  onset_threshold?: number
  frame_threshold?: number
  minimum_note_length_ms?: number
  min_freq?: number
  max_freq?: number
  melodia_trick?: boolean
  midi_tempo?: number
}

export async function submitAudio(file: File, signal: AbortSignal, opts: TranscribeOptions = {}): Promise<string> {
  try {
    const params: Record<string, string> = {}
    for (const [k, v] of Object.entries(opts)) if (v !== undefined && v !== null) params[k] = String(v)
    const { data } = await http.post<{ job_id: string }>('/transcribe-audio', file, {
      headers: { 'content-type': file.type || 'application/octet-stream' },
      params,
      signal,
    })
    return data.job_id
  } catch (err) {
    throw new Error(errorMessage(err, 'No se pudo enviar el audio'))
  }
}

export async function retranscribeJob(jobId: string, opts: TranscribeOptions = {}, signal?: AbortSignal): Promise<string> {
  try {
    const params: Record<string, string> = {}
    for (const [k, v] of Object.entries(opts)) if (v !== undefined && v !== null) params[k] = String(v)
    const { data } = await http.post<{ job_id: string }>(`/jobs/${encodeURIComponent(jobId)}/retranscribe`, null, { params, signal })
    return data.job_id
  } catch (err) {
    throw new Error(errorMessage(err, 'No se pudo re-transcribir'))
  }
}

export async function getJob(jobId: string, signal?: AbortSignal): Promise<TranscriptionJob> {
  const { data } = await http.get<TranscriptionJob>(`/jobs/${encodeURIComponent(jobId)}`, { signal })
  return data
}

export async function getNotes(jobId: string, signal?: AbortSignal): Promise<PianoRollNote[]> {
  const { data } = await http.get<PianoRollNote[]>(`/jobs/${encodeURIComponent(jobId)}/notes`, { signal })
  return data
}

export async function updateNotes(jobId: string, notes: PianoRollNote[], signal?: AbortSignal): Promise<PianoRollNote[]> {
  const { data } = await http.put<PianoRollNote[]>(`/jobs/${encodeURIComponent(jobId)}/notes`, notes, { signal })
  return data
}

export async function getMidiFile(jobId: string): Promise<Blob> {
  const { data } = await http.get(`/jobs/${encodeURIComponent(jobId)}/midi`, { responseType: 'blob' })
  return data as Blob
}

export async function renderMidi(file: File, signal: AbortSignal): Promise<Blob> {
  try {
    const { data } = await http.post('/render-midi', file, {
      headers: { 'content-type': 'audio/midi' },
      responseType: 'blob',
      signal,
    })
    return data as Blob
  } catch (err) {
    throw new Error(errorMessage(err, 'No se pudo generar audio para el MIDI'))
  }
}

export async function getJobAudio(jobId: string, signal: AbortSignal): Promise<Blob> {
  try {
    const { data } = await http.get(`/jobs/${encodeURIComponent(jobId)}/audio`, {
      responseType: 'blob',
      signal,
    })
    return data as Blob
  } catch (err) {
    throw new Error(errorMessage(err, 'No se pudo cargar el audio renderizado'))
  }
}

export interface Song {
  id: string
  name: string
  created_at: string
  original_audio_path: string | null
  bpm: number | null
  duration_seconds: number | null
}

export interface SongVersion {
  id: string
  song_id: string
  label: string
  notes_json: string
  midi_blob: number[] | null
  rendered_audio_path: string | null
  created_at: string
}

export interface NewSong {
  name: string
  original_audio_path?: string | null
  bpm?: number | null
  duration_seconds?: number | null
}

export interface NewSongVersion {
  label: string
  notes_json: string
  midi_blob?: number[] | null
  rendered_audio_path?: string | null
}

function isSqliteUnavailable(err: unknown): boolean {
  return axios.isAxiosError(err) && err.response?.status === 400
    && typeof (err.response.data as { error?: string } | undefined)?.error === 'string'
    && ((err.response.data as { error?: string }).error ?? '').includes('sqlite no habilitado')
}

export async function createSong(input: NewSong): Promise<Song | null> {
  try {
    const { data } = await http.post<Song>('/songs', input)
    return data
  } catch (err) {
    if (isSqliteUnavailable(err)) return null
    throw new Error(errorMessage(err, 'No se pudo guardar la canción'))
  }
}

export async function createSongVersion(songId: string, input: NewSongVersion): Promise<SongVersion | null> {
  try {
    const { data } = await http.post<SongVersion>(`/songs/${encodeURIComponent(songId)}/versions`, input)
    return data
  } catch (err) {
    if (isSqliteUnavailable(err)) return null
    throw new Error(errorMessage(err, 'No se pudo guardar la versión'))
  }
}

export function wsJobUrl(jobId: string): string {
  const base = getApiBase()
  const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
  if (base.startsWith('http')) return `${base.replace(/^http/, 'ws')}/ws/${encodeURIComponent(jobId)}`
  return `${proto}//${window.location.host}${base}/ws/${encodeURIComponent(jobId)}`
}
