import type { TranscribeOptions } from '../../../api/client'

export const MAX_FILE_SIZE = 100 * 1024 * 1024
export const MAX_AUDIO_DURATION_SECONDS = 12 * 60

export function readAudioDuration(file: File): Promise<number | null> {
  const audio = new Audio()
  const source = URL.createObjectURL(file)
  return new Promise((resolve) => {
    const finish = (duration: number | null) => {
      audio.onloadedmetadata = null
      audio.onerror = null
      audio.removeAttribute('src')
      URL.revokeObjectURL(source)
      resolve(duration)
    }
    audio.preload = 'metadata'
    audio.onloadedmetadata = () =>
      finish(Number.isFinite(audio.duration) ? audio.duration : null)
    audio.onerror = () => finish(null)
    audio.src = source
  })
}

export function estimateBpm(noteList: Array<{ start_time: number }>): number {
  if (noteList.length < 4) return 120
  const onsets = uniqueOnsets(noteList)
  const intervals = onsetIntervals(onsets)
  if (intervals.length < 3) return 120
  return bpmFromMedian(intervals[Math.floor(intervals.length / 2)])
}

function uniqueOnsets(noteList: Array<{ start_time: number }>): number[] {
  return [...new Set(noteList.map((n) => Math.round(n.start_time * 100) / 100))].sort(
    (a, b) => a - b,
  )
}

function onsetIntervals(onsets: number[]): number[] {
  const intervals: number[] = []
  for (let i = 1; i < onsets.length; i++) {
    const d = onsets[i] - onsets[i - 1]
    if (d > 0.15 && d < 2.0) intervals.push(d)
  }
  return intervals.sort((a, b) => a - b)
}

function bpmFromMedian(median: number): number {
  let bpmEst = Math.round(60 / median)
  while (bpmEst < 60) bpmEst *= 2
  while (bpmEst > 200) bpmEst = Math.round(bpmEst / 2)
  return bpmEst || 120
}

export function currentTranscribeOptions(store: {
  onsetThreshold: number
  frameThreshold: number
  minNoteLengthMs: number
  minFreq: number
  maxFreq: number
}): TranscribeOptions {
  return {
    onset_threshold: store.onsetThreshold,
    frame_threshold: store.frameThreshold,
    minimum_note_length_ms: store.minNoteLengthMs,
    min_freq: store.minFreq,
    max_freq: store.maxFreq,
  }
}
