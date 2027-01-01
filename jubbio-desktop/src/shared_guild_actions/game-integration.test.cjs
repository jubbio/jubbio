// Monorepo integration test. The same two game views run in the signed app
// channel and the bundled voice room. Nothing here opens a room or a socket.
const { test } = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const ts = require('typescript')
const root = path.resolve(__dirname, '../../..')
const read = name => fs.readFileSync(path.join(root, name), 'utf8').replace(/\r/g, '')
const native = name => read('jubbio-gpui/' + name)
const social = name => read('src/components/app/server/social/' + name)
const builtin = name => read('jubbio-backend/auth-service/builtin-apps/src/' + name)
const moduleFrom = text => import('data:text/javascript;base64,' + Buffer.from(text).toString('base64'))

test('the app channel launches the installed game manifest, including chess and both Okey variants', () => {
  assert.match(native('src/server.rs'), /if is_app \{\s*self\.app_pane/)
  const channel = native('src/app_channel.rs')
  assert.match(channel, /channel\.channel_type == "app"/)
  assert.match(channel, /fn app_pane[\s\S]+self\.ensure_app_launch/)
  assert.match(channel, /fn app_host_missing[\s\S]+WAYLAND_DISPLAY/)
  const bridge = native('src/app_bridge.rs')
  assert.match(bridge, /rest::apps::launch\(&api,\s*&guild,\s*&channel/)
  assert.match(bridge, /app_host::register\(app.session,\s*&launch.entry_url/)
  const main = builtin('main.js')
  assert.match(main, /kind === 'chess'[\s\S]*import\('\.\/chess-view\.js'\)/)
  for (const game of ['okey', 'okey101']) assert.ok(main.includes(game + ": () => import('./okey-view.js')"))
  assert.ok(builtin('lobby-view.js').includes("? { mode: 'untimed' }"))
  assert.ok(builtin('chess-view.js').includes("timeControl?.mode === 'untimed' ? null : clock()"))
})

test('the desktop voice room embeds the picker and limits joins to the current guild channel', () => {
  assert.match(native('build.rs'), /social_assets::embed/)
  assert.ok(native('tools/social/assets.rs').includes('tools/social/build.mjs'))
  assert.ok(native('tools/social/build.mjs').includes("['@/api/apps', 'tables.ts']"))
  assert.ok(native('tools/social/main.tsx').includes("from '@/components/app/server/social/VoiceSocialRoom'"))
  assert.ok(native('tools/social/tables.ts').includes("from '../../../src/api/apps'"))
  assert.ok(social('VoiceSocialRoom.tsx').includes("join(id, 'player', false, untimed)"))
  assert.ok(social('useVoiceGames.ts').includes('untimed ? [true]'))
  assert.ok(social('games/TablePanel.tsx').includes("onChoose(id, id === 'chess-1' && untimed)"))
  const games = social('games/EmbeddedGame.tsx')
  assert.match(games, /'chess-1': \[createChessView/)
  for (const game of ['okey', 'okey101']) assert.ok(games.includes("'" + game + "-1': [createOkeyView"))
  const allowed = native('src/voice/social/requests.rs')
  assert.match(allowed, /"tables", "chess-1" \| "okey-1" \| "okey101-1", "join"/)
  assert.ok(allowed.includes('!guild.starts_with("dm-call-") && *g == guild && *c == channel'))
  assert.ok(allowed.includes('request_json::<Value>(method, &path, &msg["body"])'))
  assert.ok(native('tools/social/bridge.ts').includes("send('request', { id, method, path, body"))
})

test('the voice client transmits untimed only when creating a new chess table', async () => {
  // Replace only imports in the actual shared TypeScript client with inert stubs.
  const source = read('src/api/apps.ts')
    .replace("import axios from '@/api/axios'", 'const axios = {post:async (path,body) => ({data:{data:{path,body}}})}')
    .replace("import i18n from '@/i18n'", 'const i18n = {}')
  const { appsAPI } = await moduleFrom(ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 },
  }).outputText)
  for (const [table, room, untimed, expected] of [
    ['chess-1', undefined, true, { settings: { mode: 'untimed' } }],
    ['chess-1', 'existing', true, { roomId: 'existing' }],
    ['chess-1', undefined, false, {}],
    ['okey-1', undefined, true, {}],
    ['okey101-1', undefined, true, {}],
  ]) {
    const result = await appsAPI.joinVoiceTable('40', '25', table, 'player', room, untimed)
    assert.equal(result.path, '/api/v1/apps/voice/40/25/tables/' + table + '/join')
    assert.deepEqual(result.body, { role: 'player', ...expected })
  }
})

test('voice and app Okey share rack grouping and local undo without changing a player’s hand', async () => {
  const views = [builtin('okey-view.js'), social('games/views/okey-view.js')]
  for (const view of views) {
    assert.ok(view.includes('const drafts = arrangeRack('))
    assert.ok(view.includes('undo = { order: [...order]'))
    assert.ok(view.includes('Per toplamı'))
  }
  const rack = builtin('okey-rack.js')
  const voiceRack = social('games/views/okey-rack.js')
  assert.equal(voiceRack.trim().split('\n').slice(1).join('\n'), rack.trim())
  const { arrangeRack } = await moduleFrom(voiceRack)
  const hand = [9, 11, 10].map(value => Object.freeze({ id: String(value), color: 1, value }))
  for (const game of ['okey', 'okey101']) {
    const groups = arrangeRack(Object.freeze(hand), { color: 0, value: 4 }, game, false)
    assert.deepEqual(groups.flatMap(group => group.tiles.map(tile => tile.id)), ['9', '10', '11'])
    assert.deepEqual(hand.map(tile => tile.value), [9, 11, 10])
  }
})
