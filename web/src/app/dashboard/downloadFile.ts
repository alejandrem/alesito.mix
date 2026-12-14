import type { Mp3WorkerResponse } from './mp3-worker'

export type DownloadFormat = 'midi' | 'wav' | 'mp3'

type SavePickerWindow = Window & {
  showSaveFilePicker?: (options?: unknown) => Promise<{ createWritable: () => Promise<{ write: (data: Blob) => Promise<void>; close: () => Promise<void> }> }>
}

const MIME: Record<DownloadFormat, string> = {
  midi: 'audio/midi',
  wav: 'audio/wav',
  mp3: 'audio/mpeg',
}

const EXT: Record<DownloadFormat, string> = {
  midi: 'mid',
  wav: 'wav',
  mp3: 'mp3',
}

export function filenameFor(name: string, format: DownloadFormat) {
  return `${name.replace(/\.[^.]+$/, '')}.${EXT[format]}`
}

export async function saveBlob(blob: Blob, filename: string, format: DownloadFormat) {
  const typed = new Blob([blob], { type: MIME[format] })
  const picker = (window as SavePickerWindow).showSaveFilePicker
  if (picker) {
    try {
      const handle = await picker({
        suggestedName: filename,
        types: [{ description: format.toUpperCase(), accept: { [MIME[format]]: [`.${EXT[format]}`] } }],
      })
      const writable = await handle.createWritable()
      await writable.write(typed)
      await writable.close()
      return
    } catch (err) {
      if (err instanceof DOMException && err.name === 'AbortError') return
    }
  }
  fallbackDownload(typed, filename)
}

function fallbackDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = filename
  link.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 1000)
}

/**
 * Convierte el WAV a MP3. La codificación corre en un Web Worker para no
 * congelar la UI; si el worker no está disponible, se hace en el hilo
 * principal como último recurso.
 */
export async function wavBlobToMp3Blob(wav: Blob): Promise<Blob> {
  if (typeof Worker !== 'undefined') {
    try {
      return await encodeInWorker(await wav.arrayBuffer())
    } catch {
      // Fallback: el buffer transferido puede estar detachado, se relee.
    }
  }
  return encodeMp3FromWav(await wav.arrayBuffer())
}

function encodeInWorker(buffer: ArrayBuffer): Promise<Blob> {
  return new Promise((resolve, reject) => {
    const worker = new Worker(new URL('./mp3-worker.ts', import.meta.url), { type: 'module' })
    const finish = () => worker.terminate()
    worker.onmessage = (event: MessageEvent<Mp3WorkerResponse>) => {
      finish()
      const data = event.data
      if ('error' in data) reject(new Error(data.error))
      else resolve(data.blob)
    }
    worker.onerror = (event) => {
      finish()
      reject(new Error(event.message || 'error en el worker de MP3'))
    }
    worker.postMessage(buffer, [buffer])
  })
}

function encodeMp3FromWav(buffer: ArrayBuffer): Promise<Blob> {
  // Import dinámico: lamejs y el parser WAV solo se cargan si el worker no
  // está disponible, en vez de duplicarse en el bundle principal.
  return Promise.all([import('./mp3'), import('./wav')]).then(([{ encodeMp3 }, { parseWav }]) => {
    const { sampleRate, channels } = parseWav(buffer)
    return encodeMp3(sampleRate, channels)
  })
}
