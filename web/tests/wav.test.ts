import assert from 'node:assert/strict'
import test from 'node:test'

import { parseWav } from '../src/app/dashboard/wav.ts'

function buildWav(options: {
  channels: number
  sampleRate: number
  bits: number
  frames: number[][]
}): ArrayBuffer {
  const { channels, sampleRate, bits, frames } = options
  const bytes = bits / 8
  const dataLength = frames.length * channels * bytes
  const buffer = new ArrayBuffer(44 + dataLength)
  const view = new DataView(buffer)
  const text = (offset: number, value: string) => {
    for (let index = 0; index < value.length; index += 1) {
      view.setUint8(offset + index, value.charCodeAt(index))
    }
  }
  text(0, 'RIFF')
  view.setUint32(4, 36 + dataLength, true)
  text(8, 'WAVE')
  text(12, 'fmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true)
  view.setUint16(22, channels, true)
  view.setUint32(24, sampleRate, true)
  view.setUint32(28, sampleRate * channels * bytes, true)
  view.setUint16(32, channels * bytes, true)
  view.setUint16(34, bits, true)
  text(36, 'data')
  view.setUint32(40, dataLength, true)
  let offset = 44
  for (const frame of frames) {
    for (let channel = 0; channel < channels; channel += 1) {
      const sample = frame[channel]
      if (bits === 16) view.setInt16(offset, sample, true)
      else if (bits === 24) {
        const value = sample < 0 ? sample + 0x1000000 : sample
        view.setUint8(offset, value & 0xff)
        view.setUint8(offset + 1, (value >> 8) & 0xff)
        view.setUint8(offset + 2, (value >> 16) & 0xff)
      } else throw new Error('bits de test no soportados')
      offset += bytes
    }
  }
  return buffer
}

test('lee WAV PCM 16 bits estéreo', () => {
  const wav = buildWav({
    channels: 2,
    sampleRate: 44100,
    bits: 16,
    frames: [
      [32767, -32768],
      [0, 16384],
    ],
  })
  const { sampleRate, channels } = parseWav(wav)
  assert.equal(sampleRate, 44100)
  assert.equal(channels.length, 2)
  assert.ok(Math.abs(channels[0][0] - 32767 / 32768) < 1e-6)
  assert.equal(channels[1][0], -1)
  assert.equal(channels[0][1], 0)
  assert.equal(channels[1][1], 0.5)
})

test('lee WAV PCM 24 bits (lo que genera FluidSynth)', () => {
  const wav = buildWav({
    channels: 1,
    sampleRate: 48000,
    bits: 24,
    frames: [[4194304], [-4194304], [0]],
  })
  const { sampleRate, channels } = parseWav(wav)
  assert.equal(sampleRate, 48000)
  assert.equal(channels.length, 1)
  assert.equal(channels[0][0], 0.5)
  assert.equal(channels[0][1], -0.5)
  assert.equal(channels[0][2], 0)
})

test('rechaza algo que no es WAV', () => {
  const buffer = new TextEncoder().encode('no soy un wav').buffer
  assert.throws(() => parseWav(buffer), /WAV válido/)
})
