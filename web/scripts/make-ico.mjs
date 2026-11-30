import fs from 'node:fs'
import path from 'node:path'

const [outFile, ...inputs] = process.argv.slice(2)
if (!outFile || inputs.length === 0) {
  console.error('usage: node make-ico.mjs out.ico in1.png in2.png ...')
  process.exit(1)
}

const images = inputs.map((file) => {
  const buf = fs.readFileSync(file)
  if (buf.readUInt32BE(0) !== 0x89504e47) throw new Error(`Not PNG: ${file}`)
  const width = buf.readUInt32BE(16)
  const height = buf.readUInt32BE(20)
  return { buf, width, height }
})

const count = images.length
const header = Buffer.alloc(6)
header.writeUInt16LE(0, 0)
header.writeUInt16LE(1, 2) // icon
header.writeUInt16LE(count, 4)

const entries = Buffer.alloc(16 * count)
let offset = 6 + entries.length
for (let i = 0; i < count; i++) {
  const { buf, width, height } = images[i]
  const e = i * 16
  entries.writeUInt8(width >= 256 ? 0 : width, e)
  entries.writeUInt8(height >= 256 ? 0 : height, e + 1)
  entries.writeUInt8(0, e + 2)
  entries.writeUInt8(0, e + 3)
  entries.writeUInt16LE(1, e + 4)
  entries.writeUInt16LE(32, e + 6)
  entries.writeUInt32LE(buf.length, e + 8)
  entries.writeUInt32LE(offset, e + 12)
  offset += buf.length
}

fs.mkdirSync(path.dirname(outFile), { recursive: true })
fs.writeFileSync(outFile, Buffer.concat([header, entries, ...images.map((i) => i.buf)]))
console.log(`wrote ${outFile}`)
