/**
 * Parser mínimo de WAV para sacar el audio del hilo principal.
 *
 * Soporta lo que produce FluidSynth (PCM 8/16/24/32 bits) y los WAV float
 * habituales. No usa `AudioContext`: así también funciona dentro de un
 * Web Worker y en los tests de Node.
 */
export interface WavData {
  sampleRate: number
  /** Un `Float32Array` por canal, ya de-intercalado y normalizado a [-1, 1]. */
  channels: Float32Array[]
}

const FORMAT_PCM = 1
const FORMAT_FLOAT = 3
const FORMAT_EXTENSIBLE = 0xfffe

export function parseWav(buffer: ArrayBuffer): WavData {
  const view = new DataView(buffer)
  if (view.byteLength < 12 || fourcc(view, 0) !== 'RIFF' || fourcc(view, 8) !== 'WAVE') {
    throw new Error('No es un archivo WAV válido')
  }

  let format = 0
  let channelCount = 0
  let sampleRate = 0
  let bitsPerSample = 0
  let dataOffset = -1
  let dataLength = 0

  let offset = 12
  while (offset + 8 <= view.byteLength) {
    const id = fourcc(view, offset)
    const size = view.getUint32(offset + 4, true)
    const body = offset + 8
    if (id === 'fmt ') {
      format = view.getUint16(body, true)
      channelCount = view.getUint16(body + 2, true)
      sampleRate = view.getUint32(body + 4, true)
      bitsPerSample = view.getUint16(body + 14, true)
      if (format === FORMAT_EXTENSIBLE && size >= 26) {
        // En WAVE_FORMAT_EXTENSIBLE el formato real está en el GUID.
        format = view.getUint16(body + 24, true)
      }
    } else if (id === 'data') {
      dataOffset = body
      dataLength = Math.min(size, view.byteLength - body)
    }
    offset = body + size + (size & 1)
  }

  if (dataOffset < 0) throw new Error('El WAV no tiene bloque de datos')
  if (channelCount <= 0 || sampleRate <= 0) throw new Error('Cabecera WAV inválida')
  if (format !== FORMAT_PCM && format !== FORMAT_FLOAT) {
    throw new Error(`Formato WAV no soportado: ${format}`)
  }

  const bytesPerSample = bitsPerSample / 8
  const frameSize = bytesPerSample * channelCount
  const frames = Math.floor(dataLength / frameSize)
  const channels = Array.from({ length: channelCount }, () => new Float32Array(frames))

  for (let frame = 0; frame < frames; frame += 1) {
    const base = dataOffset + frame * frameSize
    for (let channel = 0; channel < channelCount; channel += 1) {
      const at = base + channel * bytesPerSample
      channels[channel][frame] = readSample(view, at, format, bitsPerSample)
    }
  }
  return { sampleRate, channels }
}

function fourcc(view: DataView, offset: number): string {
  return String.fromCharCode(
    view.getUint8(offset),
    view.getUint8(offset + 1),
    view.getUint8(offset + 2),
    view.getUint8(offset + 3),
  )
}

function readSample(view: DataView, offset: number, format: number, bits: number): number {
  if (format === FORMAT_FLOAT) {
    if (bits === 32) return view.getFloat32(offset, true)
    if (bits === 64) return view.getFloat64(offset, true)
    throw new Error(`Float de ${bits} bits no soportado`)
  }
  switch (bits) {
    case 8:
      return (view.getUint8(offset) - 128) / 128
    case 16:
      return view.getInt16(offset, true) / 32768
    case 24: {
      const value =
        view.getUint8(offset) | (view.getUint8(offset + 1) << 8) | (view.getUint8(offset + 2) << 16)
      // Signo extendido de 24 a 32 bits.
      const signed = value & 0x800000 ? value - 0x1000000 : value
      return signed / 8388608
    }
    case 32:
      return view.getInt32(offset, true) / 2147483648
    default:
      throw new Error(`PCM de ${bits} bits no soportado`)
  }
}
