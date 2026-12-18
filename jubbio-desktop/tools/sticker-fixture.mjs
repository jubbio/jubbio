// Run "node tools/sticker-fixture.mjs" from jubbio-gpui, then launch a debug
// build with JUBBIO_BENCH=stickers and JUBBIO_BENCH_MANUAL=1. All state is local.
import { createServer } from 'node:http'
import { readFileSync } from 'node:fs'

const groove = readFileSync(new URL('../../src/data/stickers/9.png', import.meta.url))
const base = 'http://127.0.0.1:17889'
const builtins = JSON.parse(readFileSync(new URL('../../src/data/stickers/catalog.json', import.meta.url), 'utf8'))
  .map(row => ({ ...row, standard: true, available: true }))
const version = Number(process.env.JUBBIO_FIXTURE_PACK_VERSION || 1)
const prefix = base + '/stickers/packs/mood/v' + version + '/wave'
const official = {
  id: 'pack:mood:wave', name: 'Wave', emoji: '👋', standard: true, available: true,
  pack_id: 'mood', pack_name: 'Mood', pack_version: version, animated: true,
  image_url: prefix + '.png', sound_url: prefix.replace('127.0.0.1', 'localhost') + '.wav',
}
// Set JUBBIO_FIXTURE_PERSONAL to 0..30 to exercise empty, partial and full DM libraries.
const personalCount = Number(process.env.JUBBIO_FIXTURE_PERSONAL)
const remote = Number.isInteger(personalCount) ? Array.from({ length: Math.min(30, personalCount) }, (_, i) => {
  const id = String(9 + i % 7)
  const art = builtins.find(row => row.id === id)
  return {
    id: String(60000 + i), name: art.name, emoji: art.emoji, description: art.description,
    image_url: base + '/stickers/personal/' + id + '.png', animated: true, available: true,
    sound_url: id === '9' ? official.sound_url : undefined,
  }
}) : [54321, 54322].map(id => ({
  id: String(id), name: 'Test ' + id, image_url: base + '/stickers/' + id + '.png', animated: true,
}))
const items = [...builtins, official, ...remote]
const catalog = Array.from({ length: 160 }, (_, i) => ({
  id: 'klipy:' + (i + 1), name: 'Sample ' + (i + 1), standard: true,
  image_url: base + '/stickers/9.png', animated: true,
}))
const favorites = new Map()
const counts = {}
createServer((req, res) => {
  const url = new URL(req.url, base)
  const path = url.pathname
  const json = data => {
    res.setHeader('Content-Type', 'application/json')
    res.end(JSON.stringify(data))
  }
  if (path === '/counts') return json({ counts, saved: [...favorites.keys()] })
  const key = req.method + ' ' + path
  counts[key] = (counts[key] || 0) + 1
  if (path.startsWith('/stickers/packs/') && path.endsWith('.wav')) {
    res.setHeader('Content-Type', 'audio/wav')
    return res.end(readFileSync(new URL('../../src/data/stickers/9.wav', import.meta.url)))
  }
  if (path.startsWith('/stickers/')) {
    res.setHeader('Content-Type', 'image/png')
    const personal = /^\/stickers\/personal\/(9|1[0-5])\.png$/.exec(path)
    if (personal) return res.end(readFileSync(new URL('../../src/data/stickers/' + personal[1] + '.png', import.meta.url)))
    return res.end(groove)
  }
  if (path === '/api/v1/stickers') return json(items)
  if (path === '/api/v1/stickers/favorites') return json([...favorites.values()])
  if (path.startsWith('/api/v1/stickers/favorites/')) {
    const id = decodeURIComponent(path.split('/').pop())
    const item = [...items, ...catalog].find(s => s.id === id)
    if (item && req.method === 'PUT') favorites.set(id, item)
    if (req.method === 'DELETE') favorites.delete(id)
    res.writeHead(204)
    return res.end()
  }
  if (path.startsWith('/api/v1/stickers/klipy/')) {
    const start = Number(url.searchParams.get('pos') || '0')
    const end = start + 20
    return json({ results: catalog.slice(start, end), next: end < catalog.length ? String(end) : '' })
  }
  res.writeHead(404)
  res.end()
}).listen(17889, '127.0.0.1', () => console.log('Ready at ' + base))
