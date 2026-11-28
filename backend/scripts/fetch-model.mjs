// Descarga el modelo de Basic Pitch desde GitHub Releases sin depender de `gh`.
// Pensado para CI (Linux/Windows) y para builds de escritorio limpios.
//
// Uso:
//   node backend/scripts/fetch-model.mjs
//   MODEL_RELEASE_TAG=v0.1.0 node backend/scripts/fetch-model.mjs

import { createHash } from 'node:crypto'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const scriptDir = path.dirname(fileURLToPath(import.meta.url))
const repoRoot = path.resolve(scriptDir, '../..')
const repo = process.env.MODEL_RELEASE_REPO || 'alejandrem/basic-pitch-rs'
const destination =
  process.env.MODEL_DEST || path.join(repoRoot, 'backend/models/basic-pitch/icassp-2022')
const assets = [
  'cqt_kernels.safetensors',
  'model.safetensors',
  'model_config.json',
  'SHA256SUMS',
  'source_metadata.json',
]
const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN

function headers() {
  const result = { 'user-agent': 'alesito-mix-model-fetcher' }
  if (token) result.authorization = `Bearer ${token}`
  return result
}

async function latestTag() {
  const response = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, {
    headers: headers(),
  })
  if (!response.ok) {
    throw new Error(`GitHub API respondió ${response.status} al buscar la última release`)
  }
  const release = await response.json()
  if (!release.tag_name) throw new Error('La release no tiene tag_name')
  return release.tag_name
}

async function download(url, target) {
  const response = await fetch(url, { headers: headers() })
  if (!response.ok) {
    throw new Error(`No se pudo descargar ${url}: HTTP ${response.status}`)
  }
  const bytes = Buffer.from(await response.arrayBuffer())
  await writeFile(target, bytes)
  return bytes
}

function sha256(bytes) {
  return createHash('sha256').update(bytes).digest('hex')
}

async function verify(destinationPath) {
  const sums = await readFile(path.join(destinationPath, 'SHA256SUMS'), 'utf8')
  const expected = new Map()
  for (const line of sums.split(/\r?\n/)) {
    const match = line.trim().match(/^([a-f0-9]{64})\s+\*?(.+)$/i)
    if (match) expected.set(match[2].trim(), match[1].toLowerCase())
  }
  for (const asset of assets) {
    if (asset === 'SHA256SUMS') continue
    const wanted = expected.get(asset)
    if (!wanted) throw new Error(`SHA256SUMS no contiene ${asset}`)
    const actual = sha256(await readFile(path.join(destinationPath, asset)))
    if (actual !== wanted) {
      throw new Error(`Checksum inválido para ${asset}: esperado ${wanted}, obtenido ${actual}`)
    }
  }
}

async function main() {
  const tag = process.env.MODEL_RELEASE_TAG || (await latestTag())
  console.log(`==> Descargando modelo ${repo}@${tag}`)
  console.log(`==> Destino: ${destination}`)
  await mkdir(destination, { recursive: true })

  const base = `https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}`
  for (const asset of assets) {
    const target = path.join(destination, asset)
    await download(`${base}/${asset}`, target)
    console.log(`    ${asset}`)
  }

  await verify(destination)
  console.log('==> Modelo descargado y verificado correctamente')
}

main().catch((error) => {
  console.error(`Error: ${error.message}`)
  process.exit(1)
})
