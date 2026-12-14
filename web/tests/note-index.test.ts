import assert from 'node:assert/strict'
import test from 'node:test'

import { buildNoteIndex } from '../src/app/piano-roll/noteIndex.ts'

const notes = [
  { start_time: 0, end_time: 1 },
  { start_time: 0.5, end_time: 3 },
  { start_time: 2, end_time: 2.5 },
  { start_time: 10, end_time: 12 },
]

test('devuelve las notas que solapan el rango visible', () => {
  const index = buildNoteIndex(notes)
  assert.deepEqual(index.query(0.6, 1), [0, 1])
  assert.deepEqual(index.query(2.1, 2.2), [1, 2])
  assert.deepEqual(index.query(5, 6), [])
})

test('incluye notas largas que empezaron antes del rango', () => {
  const index = buildNoteIndex(notes)
  assert.deepEqual(index.query(2.6, 3), [1])
  assert.deepEqual(index.query(11, 11.5), [3])
})

test('el borde cuenta como solape, como en el render', () => {
  const index = buildNoteIndex(notes)
  // El render descarta `end_time < start`, así que una nota que termina justo
  // en el borde del rango se sigue dibujando.
  assert.deepEqual(index.query(1, 1.2), [0, 1])
  assert.deepEqual(index.query(0, 0), [0])
})

test('mantiene el orden de inicio y no duplica', () => {
  const index = buildNoteIndex(notes)
  const result = index.query(0, 12)
  assert.equal(new Set(result).size, result.length)
  const starts = result.map((i) => notes[i].start_time)
  assert.deepEqual(starts, [...starts].sort((a, b) => a - b))
})

test('con muchas notas solo devuelve las visibles', () => {
  const many = Array.from({ length: 10_000 }, (_, i) => ({
    start_time: i * 0.1,
    end_time: i * 0.1 + 0.05,
  }))
  const index = buildNoteIndex(many)
  const visible = index.query(500, 500.5)
  assert.ok(visible.length <= 7, `esperaba pocas, llegaron ${visible.length}`)
  assert.ok(visible.every((i) => many[i].end_time >= 500 && many[i].start_time <= 500.5))
})
