import { encodeMp3 } from './mp3'
import { parseWav } from './wav'

/** Petición/respuesta del worker de MP3. */
export type Mp3WorkerRequest = ArrayBuffer
export type Mp3WorkerResponse = { blob: Blob } | { error: string }

// Tipos de worker sin mezclar `lib.webworker` con `lib.dom` en el tsconfig.
const scope = self as unknown as {
  onmessage: ((event: MessageEvent<Mp3WorkerRequest>) => void) | null
  postMessage: (message: Mp3WorkerResponse) => void
}

scope.onmessage = (event) => {
  try {
    const { sampleRate, channels } = parseWav(event.data)
    scope.postMessage({ blob: encodeMp3(sampleRate, channels) })
  } catch (error) {
    scope.postMessage({ error: error instanceof Error ? error.message : String(error) })
  }
}
