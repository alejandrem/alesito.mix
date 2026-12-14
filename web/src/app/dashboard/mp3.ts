import { Mp3Encoder } from 'lamejs'

/** Codifica PCM float (un array por canal) a MP3 128 kbps. */
export function encodeMp3(sampleRate: number, channels: Float32Array[]): Blob {
  const channelCount = Math.min(2, Math.max(1, channels.length))
  const encoder = new Mp3Encoder(channelCount, sampleRate, 128)
  const left = floatToInt16(channels[0])
  const right = channelCount > 1 ? floatToInt16(channels[1]) : left
  const chunks: BlobPart[] = []
  const block = 1152
  for (let index = 0; index < left.length; index += block) {
    const l = left.subarray(index, index + block)
    const r = channelCount > 1 ? right.subarray(index, index + block) : undefined
    const mp3 = encoder.encodeBuffer(l, r)
    if (mp3.length > 0) chunks.push(new Uint8Array(mp3))
  }
  const end = encoder.flush()
  if (end.length > 0) chunks.push(new Uint8Array(end))
  return new Blob(chunks, { type: 'audio/mpeg' })
}

function floatToInt16(input: Float32Array): Int16Array {
  const out = new Int16Array(input.length)
  for (let index = 0; index < input.length; index += 1) {
    const sample = Math.max(-1, Math.min(1, input[index]))
    out[index] = sample < 0 ? sample * 0x8000 : sample * 0x7fff
  }
  return out
}
