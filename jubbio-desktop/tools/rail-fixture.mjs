// Start before JUBBIO_BENCH=rail. Loopback only, same port as the sticker fixture.
import { createServer } from 'node:http'

const items = new Map()
for (let n = 1; n <= 16; n++) {
  const guild_id = String(n)
  const folder_id = [3, 4].includes(n) ? '90' : n === 6 ? '91' : null
  items.set(guild_id, { id: String(100 + n), guild_id, type: 'guild', folder_id, rank: 10 * n })
}
items.set('90', { id: '90', type: 'folder', rank: 25 })
items.set('91', { id: '91', type: 'folder', rank: 55 })

let next = 92
function response({ rank, ...item }) {
  return { ...item, position: 'a' + rank.toFixed(5).padStart(9, '0') }
}

createServer(async (req, res) => {
  const send = (status, value) => {
    res.writeHead(status, { 'Content-Type': 'application/json' })
    res.end(JSON.stringify(value))
  }
  const base = '/api/v1/users/@me/'
  const move = req.url.match(/^\/api\/v1\/users\/@me\/guild-list\/(\d+)\/position$/)
  const create = req.method === 'POST' && req.url === base + 'guild-folders'
  if (!create && !(move && req.method === 'PATCH')) return send(404, {})
  let raw = ''
  for await (const chunk of req) raw += chunk
  const payload = JSON.parse(raw)
  console.log(JSON.stringify(create ? ['create', payload.name] : [
    ...('folder_id' in payload ? ['guild', move[1], payload.folder_id] : ['folder', move[1]]),
    payload.prev_item_id, payload.next_item_id,
  ]))
  if (create) {
    const id = String(next++)
    const folder = { ...payload, id, type: 'folder', rank: 1 }
    items.set(id, folder)
    return send(200, response(folder))
  }
  const item = items.get(move[1])
  const { prev_item_id: prev, next_item_id: after, folder_id: folder } = payload
  if (!item || (item.type === 'guild') !== ('folder_id' in payload) ||
      prev === undefined || after === undefined || (folder && items.get(folder)?.type !== 'folder') ||
      [prev, after].some(id => id && (!items.has(id) || id === move[1]))) {
    return send(400, { message: 'Invalid position request' })
  }
  const old = item.folder_id
  const a = items.get(prev)?.rank ?? 0
  const b = items.get(after)?.rank ?? a + 20
  if (a >= b) return send(400, { message: 'Invalid neighbours' })
  item.rank = (a + b) / 2
  item.folder_id = folder
  let deleted_folder_id
  if (old && ![...items.values()].some(row => row.folder_id === old)) {
    items.delete(old)
    deleted_folder_id = old
  }
  send(200, { item: response(item), deleted_folder_id })
}).listen(17889, '127.0.0.1', () => console.log('Rail fixture ready'))
