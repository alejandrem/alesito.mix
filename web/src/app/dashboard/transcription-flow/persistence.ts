import { createSong, createSongVersion, getMidiFile } from '../../../api/client'
import type { PianoRollNote } from '../../../midi.js'

type PersistStore = {
  currentSongId: string | null
  selectedFile: File | null
  bpm: number
  durationSeconds: number
  notes: PianoRollNote[]
  jobId: string | null
  fileKind: 'audio' | 'midi' | null
}

export function createPersistence(store: PersistStore) {
  let versionCount = 0

  async function ensureSong(): Promise<string | null> {
    if (store.currentSongId) return store.currentSongId
    if (!store.selectedFile) return null
    try {
      return await createSongRecord()
    } catch {
      return null
    }
  }

  async function createSongRecord(): Promise<string | null> {
    const song = await createSong({
      name: store.selectedFile!.name.replace(/\.[^.]+$/, ''),
      bpm: store.bpm || null,
      duration_seconds: store.durationSeconds || null,
    })
    if (!song) return null
    store.currentSongId = song.id
    versionCount = 0
    return song.id
  }

  async function saveVersion(label: string): Promise<void> {
    const songId = await ensureSong()
    if (!songId || store.notes.length === 0) return
    try {
      await persistVersion(songId, label)
    } catch {
      // La persistencia es best-effort: no debe romper el flujo principal.
    }
  }

  async function persistVersion(songId: string, label: string): Promise<void> {
    const version = await createSongVersion(songId, {
      label,
      notes_json: JSON.stringify(store.notes),
      midi_blob: await resolveMidiBlob(),
    })
    if (version) versionCount += 1
  }

  async function resolveMidiBlob(): Promise<string | null> {
    if (store.jobId) return midiFromJob(store.jobId)
    if (store.fileKind === 'midi' && store.selectedFile) return midiFromFile(store.selectedFile)
    return null
  }

  function resetVersionCount() {
    versionCount = 0
  }

  function nextVersionLabel() {
    return `Edición ${versionCount + 1}`
  }

  return { ensureSong, saveVersion, resetVersionCount, nextVersionLabel }
}

async function midiFromJob(jobId: string): Promise<string | null> {
  try {
    const midi = await getMidiFile(jobId)
    return toBase64(new Uint8Array(await midi.arrayBuffer()))
  } catch {
    return null
  }
}

async function midiFromFile(file: File): Promise<string | null> {
  try {
    return toBase64(new Uint8Array(await file.arrayBuffer()))
  } catch {
    return null
  }
}

/** MIDI en base64: el backend lo guarda como bytes, no como array de números. */
function toBase64(bytes: Uint8Array): string {
  let binary = ''
  const chunk = 0x8000
  for (let index = 0; index < bytes.length; index += chunk) {
    binary += String.fromCharCode(...bytes.subarray(index, index + chunk))
  }
  return btoa(binary)
}
