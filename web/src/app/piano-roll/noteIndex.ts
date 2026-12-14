/**
 * Índice temporal de notas para no recorrer todas en cada frame.
 *
 * Las notas se ordenan una vez por inicio y se guarda el máximo final
 * acumulado. Para consultar un rango [start, end]:
 *   1. búsqueda binaria del último inicio <= end,
 *   2. se recorre hacia atrás mientras el máximo final acumulado >= start.
 *
 * Así el coste por frame es O(log n + notas visibles) en vez de O(n).
 */
export interface TimedNote {
  start_time: number
  end_time: number
}

export interface NoteIndex {
  /** Índices de notas que solapan [start, end], en orden de inicio. */
  query(start: number, end: number): number[]
}

export function buildNoteIndex(notes: readonly TimedNote[]): NoteIndex {
  const order = notes.map((_, index) => index)
  order.sort((a, b) => notes[a].start_time - notes[b].start_time || a - b)

  const starts = new Float64Array(order.length)
  const prefixMaxEnd = new Float64Array(order.length)
  let maxEnd = -Infinity
  for (let position = 0; position < order.length; position += 1) {
    const note = notes[order[position]]
    starts[position] = note.start_time
    maxEnd = Math.max(maxEnd, note.end_time)
    prefixMaxEnd[position] = maxEnd
  }

  return {
    query(start, end) {
      // Primer índice cuyo inicio ya supera `end`.
      let low = 0
      let high = starts.length
      while (low < high) {
        const middle = (low + high) >> 1
        if (starts[middle] <= end) low = middle + 1
        else high = middle
      }
      const result: number[] = []
      for (let position = low - 1; position >= 0; position -= 1) {
        // Si ni la nota más larga vista hasta aquí llega a `start`, las
        // anteriores tampoco pueden solapar.
        if (prefixMaxEnd[position] < start) break
        const index = order[position]
        if (notes[index].end_time >= start) result.push(index)
      }
      return result.reverse()
    },
  }
}
