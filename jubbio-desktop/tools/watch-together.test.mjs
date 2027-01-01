// Execute the actual embedded player with a fake WebView. No media or site
// is contacted. Only the native, per-view state route is available.
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import assert from 'node:assert/strict'
import vm from 'node:vm'

const documentHTML = await readFile(new URL('watch-together.html', import.meta.url), 'utf8')
const script = documentHTML.match(/<script>([\s\S]*?)<\/script>/)[1].replace('__WATCH_KEY__', '812')
const yt = { id: 'sample12345', epoch: 16, pos: 13, playing: true }

function element() {
  const events = new Map()
  return {
    hidden: true, src: '', style: {},
    addEventListener(name, f) { events.set(name, f) },
    fire(name, event) { events.get(name)?.(event) },
    removeAttribute(name) { this[name] = '' },
    contentWindow: { commands: [], postMessage(message) { this.commands.push(JSON.parse(message)) } },
  }
}

async function player(model, protocol = 'https:') {
  const iframe = element(), error = element()
  const nodes = { iframe, '#error': error }
  let rerun, now = 1000
  const reports = []
  const context = vm.createContext({
    window: element(),
    document: { querySelector: selector => nodes[selector] },
    location: { hostname: 'embed.localhost', protocol, origin: protocol + '//embed.localhost' },
    URLSearchParams,
    Date: { now: () => now },
    setTimeout(f) { rerun = f },
    async fetch(path, options) {
      assert.equal(path, '/watch-state/812')
      if (options.method === 'POST') reports.push(JSON.parse(options.body))
      if (model === 'disconnected') throw new Error('test disconnect')
      return { json: async () => model }
    },
  })
  await vm.runInContext(script, context)
  return {
    iframe, error, reports,
    advance(ms) { now += ms },
    report(info, source = iframe.contentWindow, origin = "https://www.youtube.com") {
      context.window.fire("message", { origin, source, data: JSON.stringify({ event: "infoDelivery", info }) })
    },
    ready() {
      context.window.fire("message", { origin: "https://www.youtube.com", source: iframe.contentWindow,
        data: JSON.stringify({ event: "infoDelivery", info: { currentTime: 0, playerState: 2 } }) })
    },
    async refresh(data) {
      model = data
      const run = rerun
      rerun = undefined
      if (run) await run()
    },
  }
}

test('only a YouTube video id can open a player', async () => {
  for (const id of ['twitch:demo', 'radio:demo', 'https://example.org/video', '']) {
    const p = await player({ ...yt, id })
    assert.equal(p.iframe.src, '')
  }
  assert.match(documentHTML, /frame-src https:\/\/www\.youtube\.com;/)
  assert.doesNotMatch(documentHTML, /<audio|twitch|radio\./i)
})

test('rejects malformed positions, revisions and permission fields before mounting an iframe', async () => {
  for (const invalid of [{ pos: -1 }, { pos: 172800 }, { epoch: 1.5 }, { controls: 'false' }, { playing: 1 }]) {
    const p = await player({ ...yt, ...invalid })
    assert.equal(p.iframe.src, '')
  }
})

test('a viewer can use captions locally but cannot issue playback commands', async () => {
  const viewer = { ...yt, controls: false }
  const p = await player(viewer)
  assert.equal(new URL(p.iframe.src).searchParams.get('disablekb'), '1')
  assert.equal(p.iframe.style.pointerEvents, 'none')
  assert.equal(p.iframe.tabIndex, -1)
  p.ready()
  await p.refresh({ ...viewer, captions: true })
  assert.equal(p.iframe.contentWindow.commands.at(-1).func, 'loadModule')
  p.advance(1000)
  p.report({ currentTime: 14.8, duration: 322.2, playerState: 1 })
  await p.refresh(viewer)
  assert.equal(p.iframe.contentWindow.commands.at(-1).func, 'unloadModule')
  assert.deepEqual(p.reports, [{ epoch: 16, time: 14, duration: 322, seek: false }])
})

test('the owner sends local changes once without echoing a native seek, and loses controls on handoff', async () => {
  const owner = { ...yt, controls: true }
  const p = await player(owner)
  const url = new URL(p.iframe.src)
  assert.equal(url.searchParams.get('controls'), '1')
  assert.equal(p.iframe.style.pointerEvents, 'auto')
  assert.equal(p.iframe.tabIndex, 0)
  p.ready()
  p.report({ currentTime: 13, duration: 100, playerState: 1 })
  await p.refresh(owner)
  assert.deepEqual(p.reports, [])
  p.advance(1000)
  p.report({ currentTime: 33, playerState: 2 })
  await p.refresh(owner)
  assert.deepEqual(p.reports[0], { epoch: 16, time: 33, duration: 100, change: false, seek: true })
  const remote = { ...owner, pos: 10, epoch: 17, playing: false }
  await p.refresh(remote)
  assert.equal(p.reports[1].change, undefined)
  assert.equal(p.reports[1].seek, false)
  p.report({ currentTime: 10, playerState: 2 })
  await p.refresh(remote)
  p.advance(1000)
  await p.refresh({ ...remote, controls: false })
  assert.deepEqual(p.reports.at(-1), { epoch: 17, time: 10, duration: 100, seek: false })
  assert.equal(new URL(p.iframe.src).searchParams.get('controls'), '0')
  assert.equal(p.iframe.style.pointerEvents, 'none')
  assert.equal(p.iframe.tabIndex, -1)
})

test('only events from the currently mounted YouTube frame can change the measured clock', async () => {
  const p = await player(yt)
  const data = { currentTime: 88, duration: 300, playerState: 1 }
  p.report(data, {})
  p.report(data, p.iframe.contentWindow, 'https://example.invalid')
  await p.refresh(yt)
  p.advance(1000)
  await p.refresh(yt)
  assert.deepEqual(p.reports, [])
  assert.equal(p.iframe.contentWindow.commands.some(event => event.func), false)
  p.ready()
  p.advance(1000)
  p.report({ currentTime: 200000, duration: -1 })
  await p.refresh(yt)
  assert.deepEqual(p.reports.at(-1), { epoch: 16, time: 0, duration: 0, seek: false })
  await p.refresh(null)
  const count = p.reports.length
  p.report(data)
  await p.refresh(yt)
  assert.equal(p.reports.length, count)
})

test('a replaced or closed player cannot load the next video', async () => {
  const p = await player(yt)
  await p.refresh({ ...yt, id: 'other123456' })
  assert.equal(p.iframe.src, '')
  await p.refresh(yt)
  assert.equal(p.iframe.src, '')
})

test('synchronizes playback and seeks and pauses on the next update', async () => {
  const p = await player(yt)
  p.ready()
  const { commands } = p.iframe.contentWindow
  assert.equal(commands.at(-1).func, 'playVideo')
  await p.refresh({ ...yt, epoch: 17, pos: 33, playing: false })
  assert.equal(commands.at(-2).func, 'seekTo')
  assert.equal(commands.at(-2).args[0], 33)
  assert.equal(commands.at(-1).func, 'pauseVideo')
  await p.refresh('disconnected')
  assert.equal(new URL(p.iframe.src).pathname, '/embed/sample12345')
})

test('existing video player still takes a valid ID and drops the source on revocation', async () => {
  const p = await player(yt)
  const url = new URL(p.iframe.src)
  assert.equal(url.origin, 'https://www.youtube.com')
  assert.equal(url.pathname, '/embed/sample12345')
  assert.equal(url.searchParams.get('start'), '13')
  await p.refresh(null)
  assert.equal(p.iframe.src, '')
})
