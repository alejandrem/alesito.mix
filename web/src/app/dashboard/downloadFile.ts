import { Mp3Encoder } from 'lamejs'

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

export async function wavBlobToMp3Blob(wav: Blob): Promise<Blob> {
  const { buffer, close } = await decodeAudio(wav)
  try {
    return encodeMp3(buffer)
  } finally {
    await close()
  }
}

async function decodeAudio(blob: Blob): Promise<{ buffer: AudioBuffer; close: () => Promise<void> }> {
  const Ctx = window.AudioContext || (window as Window & { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
  if (!Ctx) throw new Error('AudioContext no disponible')
  const ctx = new Ctx()
  const data = await blob.arrayBuffer()
  const buffer = await ctx.decodeAudioData(data.slice(0))
  return { buffer, close: () => ctx.close().catch(() => undefined) }
}

function encodeMp3(buffer: AudioBuffer): Blob {
  const channels = Math.min(2, Math.max(1, buffer.numberOfChannels))
  const encoder = new Mp3Encoder(channels, buffer.sampleRate, 128)
  const left = floatToInt16(buffer.getChannelData(0))
  const right = channels > 1 ? floatToInt16(buffer.getChannelData(1)) : left
  const chunks: BlobPart[] = []
  const block = 1152
  for (let i = 0; i < left.length; i += block) {
    const l = left.subarray(i, i + block)
    const r = channels > 1 ? right.subarray(i, i + block) : undefined
    const mp3 = encoder.encodeBuffer(l, r)
    if (mp3.length > 0) chunks.push(new Uint8Array(mp3))
  }
  const end = encoder.flush()
  if (end.length > 0) chunks.push(new Uint8Array(end))
  return new Blob(chunks, { type: 'audio/mpeg' })
}

function floatToInt16(input: Float32Array): Int16Array {
  const out = new Int16Array(input.length)
  for (let i = 0; i < input.length; i++) {
    const s = Math.max(-1, Math.min(1, input[i]))
    out[i] = s < 0 ? s * 0x8000 : s * 0x7fff
  }
  return out
}
