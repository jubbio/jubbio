// Mixed encrypted audio. Two Chrome clients stay on the call for the native leave/rejoin sequence.
const { chromium } = require(process.env.RTC_PLAYWRIGHT || 'playwright')
const { buildSync } = require('esbuild')
const { spawn } = require('node:child_process')
const { createServer } = require('node:http')
const { readFileSync } = require('node:fs')
const { once } = require('node:events')

async function join({ id, token }) {
  const { Room, RoomEvent, Track, AutomaticVoiceEncryption } = window.probe
  const exchange = await AutomaticVoiceEncryption.create()
  const worker = new Worker('/worker.js', { type: 'module' })
  exchange.provider.configureWorker?.(worker)
  const room = new Room({ e2ee: { keyProvider: exchange.provider, worker } })
  exchange.bind(room)
  await room.setE2EEEnabled(true)
  const ctx = new AudioContext({ sampleRate: 48000 })
  await ctx.resume()
  const silent = ctx.createGain()
  silent.gain.value = 0
  silent.connect(ctx.destination)
  const observations = {}
  const nodes = []
  await ctx.audioWorklet.addModule(URL.createObjectURL(new Blob([`
    class Monitor extends AudioWorkletProcessor {
      n = 0; peak = 0; gap = 0; max = 0; active = 0
      process(inputs) {
        for (const sample of inputs[0][0] || []) {
          this.peak = Math.max(this.peak, Math.abs(sample))
          if (++this.n !== 480) continue
          if (this.peak > 0.007) { this.gap = 0; this.active++ }
          else if (this.active > 100) this.max = Math.max(++this.gap, this.max)
          if (this.gap || (this.active && this.active % 10 === 0)) {
            this.port.postMessage({ active: this.active, gapMs: this.max * 10 })
          }
          this.n = this.peak = 0
        }
        return true
      }
    }
    registerProcessor('monitor', Monitor)
  `], { type: 'application/javascript' })))
  room.on(RoomEvent.TrackSubscribed, (track, pub, p) => {
    if (!['0', '5', '6'].includes(p.identity) && p.identity !== '4') return
    if (!pub.isEncrypted) throw new Error('expected encrypted track')
    const el = track.attach()
    el.muted = true
    document.body.append(el)
    const reader = new AudioWorkletNode(ctx, 'monitor')
    const input = ctx.createMediaStreamSource(new MediaStream([track.mediaStreamTrack]))
    input.connect(reader).connect(silent)
    nodes.push(reader, input)
    reader.port.onmessage = ({ data }) => { observations[p.identity] = data }
  })
  await room.connect('ws://127.0.0.1:17880', token)
  const tone = ctx.createOscillator()
  tone.frequency.value = (5 + id) * 100
  const gain = ctx.createGain()
  gain.gain.value = 0.05
  const out = ctx.createMediaStreamDestination()
  tone.connect(gain).connect(out)
  tone.start()
  await room.localParticipant.publishTrack(out.stream.getAudioTracks()[0], {
    source: Track.Source.Microphone, dtx: false, red: true,
  })
  window.test = { room, nodes, observations, exchange, tone, ctx }
}

async function run() {
  const bundle = buildSync({
    stdin: {
      resolveDir: process.cwd(),
      contents: "export {Room, RoomEvent, Track} from 'livekit-client'; export {AutomaticVoiceEncryption} from '../src/services/voice/automaticEncryption.ts'",
    },
    bundle: true, format: 'iife', globalName: 'probe', write: false,
  }).outputFiles[0].contents
  const worker = readFileSync(require.resolve('livekit-client/e2ee-worker'))
  const legacy = process.env.RTC_V1_BUNDLE && readFileSync(process.env.RTC_V1_BUNDLE)
  const server = createServer((req, res) => {
    if (req.url === '/') return res.end('<!doctype html><script src="/bundle.js"></script>')
    if (req.url === '/v1') return res.end('<!doctype html><script src="/legacy.js"></script>')
    res.setHeader('Content-Type', 'application/javascript')
    res.end(req.url === '/worker.js' ? worker : req.url === '/legacy.js' ? legacy : bundle)
  })
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  let browser, child
  try {
    browser = await chromium.launch({ channel: 'chrome', headless: true,
      args: ['--autoplay-policy=no-user-gesture-required', '--disable-background-timer-throttling',
        '--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding'] })
    const pages = []
    const start = async (id, path = '/') => {
      const page = await browser.newPage()
      page.on('pageerror', e => console.error('web peer', id, e.message))
      await page.goto('http://127.0.0.1:' + server.address().port + path)
      await page.evaluate(join, { id, token: process.env['TEST_TOKEN_' + id] })
      return page
    }
    for (const id of [5, 6]) pages.push(await start(id))
    if (!process.argv[2]) {
      const wait = ms => new Promise(resolve => setTimeout(resolve, ms))
      await wait(3500)
      for (const count of [1, 2]) {
        const transient = []
        for (let i = 1; i <= count; i++) transient.push(await start(i))
        await wait(3000)
        await Promise.all(transient.map(page => page.evaluate(() => window.test.room.disconnect())))
        await Promise.all(transient.map(page => page.close()))
        await wait(3500)
        const stats = await Promise.all(pages.map(page => page.evaluate(() => window.test.observations)))
        console.log('Web after', count, 'departures', stats)
        if (stats.some(row => Object.keys(row).length !== 1 ||
            Object.values(row).some(s => s.active < count * 600 || s.gapMs > 0))) process.exitCode = 1
      }
      if (legacy) {
        // Join an original v1 client after several rotations on both publishers.
        const old = await start(4, '/v1')
        await wait(4000)
        const rows = await Promise.all([...pages, old].map(page => page.evaluate(() => window.test.observations)))
        console.log('v1 interoperability', rows)
        for (const row of rows) {
          if (Object.keys(row).length !== 2 || Object.values(row).some(s => s.active < 200 || s.gapMs > 0))
            throw new Error('v1 interoperability failed')
        }
      }
      return
    }
    const { TEST_TOKEN_5, TEST_TOKEN_6, ...env } = process.env
    if (legacy) env.TEST_V1 = '1'
    child = spawn(process.argv[2], [], { env: { ...env, TEST_WEB: '1' }, stdio: ['ignore', 'pipe', 'inherit'] })
    let snapshot
    child.stdout.on('data', data => {
      process.stdout.write(data)
      if (legacy && data.toString().includes('ready for v1')) {
        start(4, '/v1').then(page => pages.push(page)).catch(e => console.error(e.message))
      }
      if (data.toString().includes('measurements complete')) {
        snapshot = Promise.all(pages.map(page => page.evaluate(() => window.test.observations)))
      }
    })
    const [code] = await once(child, 'close')
    if (!snapshot) snapshot = Promise.all(pages.map(page => page.evaluate(() => window.test.observations)))
    const stats = await snapshot
    console.log('Web audio', stats)
    if (stats.length !== (legacy ? 3 : 2) || stats.some((row, i) =>
      Object.keys(row).length !== (legacy ? 3 : 2) ||
      Object.entries(row).some(([id, s]) => s.active < (i === 2 || id === '4' ? 200 : 3800) || s.gapMs > 0)
    )) throw new Error('web audio interrupted')
    if (code !== 0) throw new Error('native audio interrupted')
  } finally {
    if (child && child.exitCode === null) child.kill()
    if (browser) await browser.close()
    server.close()
  }
}
run().catch(e => { console.error(e.message); process.exitCode = 1 })
