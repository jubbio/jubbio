// Browser peer for rtc_latency. All timestamps use the same host clock as Rust.
const http = require('node:http')
const fs = require('node:fs')
const { chromium } = require(process.env.RTC_PLAYWRIGHT || 'playwright')

async function measure({ url, token, kind, start, switchQuality, hd }) {
  const lk = window.LivekitClient
  const room = new lk.Room({ adaptiveStream: false, dynacast: false })
  const now = () => performance.timeOrigin + performance.now()
  const mark = (direction, id, at) => console.log('MARK', direction, id, at.toFixed(3))
  const ctx = new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' })
  await ctx.resume()
  const worklet = await (await fetch('/audio.js')).text()
  await ctx.audioWorklet.addModule(
    URL.createObjectURL(new Blob([worklet], { type: 'text/javascript' }))
  )
  const silence = ctx.createGain()
  silence.gain.value = 0
  silence.connect(ctx.destination)
  const nodes = []
  function observeAudio(node) {
    // Render-frame deltas preserve the time of the first qualifying window, even if
    // the confirming window arrives later. Map the render clock at port delivery.
    node.port.onmessage = ({ data }) => mark(data.direction, data.id, now() - data.ageMs)
    nodes.push(node)
  }
  room.on(lk.RoomEvent.TrackSubscribed, (track) => {
    if (track.kind === 'audio') {
      const element = track.attach()
      element.muted = true
      document.body.append(element)
      element.play().catch(() => {})
      const source = ctx.createMediaStreamSource(new MediaStream([track.mediaStreamTrack]))
      const reader = new AudioWorkletNode(ctx, 'markers')
      observeAudio(reader)
      nodes.push(source)
      source.connect(reader).connect(silence)
      return
    }
    if (track.receiver && 'jitterBufferTarget' in track.receiver)
      track.receiver.jitterBufferTarget = 20
    const el = track.attach()
    el.muted = true
    document.body.append(el)
    el.play().catch(() => {})
    const c = document.createElement('canvas')
    c.width = 48
    c.height = 2
    const g = c.getContext('2d', { willReadFrequently: true })
    let last = -1
    let size = ''
    function sample(_, metadata) {
      const at = now()
      if (switchQuality) console.log('PAINT', metadata.presentedFrames, at.toFixed(3))
      if (size !== el.videoWidth + 'x' + el.videoHeight) {
        size = el.videoWidth + 'x' + el.videoHeight
        console.log('SIZE', track.sid, el.videoWidth, el.videoHeight)
      }
      g.drawImage(el, 0, 0, 48, 2)
      const data = g.getImageData(0, 0, 48, 2).data
      let id = 0,
        valid = true
      for (let bit = 0; bit < 12; bit++) {
        const x = 4 * bit + 2,
          on = data[x * 4] > 128
        if (data[(48 + x) * 4] > 128 === on) valid = false
        if (on) id |= 1 << bit
      }
      if (valid && id !== last && id !== 4095) {
        mark('rx', id, at)
        last = id
      }
      el.requestVideoFrameCallback(sample)
    }
    el.requestVideoFrameCallback(sample)
  })
  await room.connect(url, token)
  let interval
  if (kind === 'audio') {
    const generator = new AudioWorkletNode(ctx, 'markers', {
      numberOfInputs: 0,
      outputChannelCount: [1],
      processorOptions: {
        startFrame: Math.round((ctx.currentTime + (start - now()) / 1000) * 48000),
      },
    })
    const dest = ctx.createMediaStreamDestination()
    observeAudio(generator)
    generator.connect(dest)
    await room.localParticipant.publishTrack(dest.stream.getAudioTracks()[0], {
      source: lk.Track.Source.Microphone,
      audioPreset: { maxBitrate: 96000 },
      dtx: false,
      red: true,
    })
  } else {
    const baseWidth = hd ? 1280 : 640,
      baseHeight = hd ? 720 : 360,
      bitrate = hd ? 2500000 : 1200000
    const c = document.createElement('canvas')
    c.width = baseWidth
    c.height = baseHeight
    const g = c.getContext('2d')
    let last = -1
    let publication
    const stream = c.captureStream(0),
      track = stream.getVideoTracks()[0]
    interval = setInterval(() => {
      const elapsed = now() - start
      const id = elapsed < 0 ? 4095 : Math.floor(elapsed * 0.03)
      if (id === last && id !== 4095) return
      const reduced = switchQuality && elapsed >= 5000 && elapsed < 10000
      if (reduced && id % 2) return
      const width = reduced ? baseWidth / 2 : baseWidth,
        height = reduced ? baseHeight / 2 : baseHeight
      if (c.width !== width) {
        c.width = width
        c.height = height
        const sender = publication.track.sender,
          params = sender.getParameters()
        for (const encoding of params.encodings) {
          encoding.maxFramerate = reduced ? 15 : 30
          encoding.maxBitrate = reduced ? Math.floor(bitrate / 3) : bitrate
        }
        sender.setParameters(params).catch((e) => console.error('SETTINGS', e.message))
      }
      for (let bit = 0; bit < 12; bit++) {
        const x = Math.floor((bit * width) / 12),
          w = Math.floor(((bit + 1) * width) / 12) - x
        for (let row = 0; row < 2; row++) {
          g.fillStyle = ((id >> bit) & 1) ^ row ? '#eee' : '#111'
          g.fillRect(x, (row * height) / 2, w, height / 2)
        }
      }
      if (id !== 4095) mark('tx', id, now())
      track.requestFrame()
      last = id
    }, 1000 / 30)
    const encoding = { maxBitrate: bitrate, maxFramerate: 30 }
    publication = await room.localParticipant.publishTrack(track, {
      source: kind === 'screen' ? lk.Track.Source.ScreenShare : lk.Track.Source.Camera,
      videoCodec: 'vp8',
      simulcast: false,
      videoEncoding: encoding,
      screenShareEncoding: encoding,
    })
  }
  await new Promise((r) => setTimeout(r, Math.max(0, start + 17000 - now())))
  clearInterval(interval)
  await room.disconnect()
  await ctx.close()
}

;(async () => {
  const server = http.createServer((req, res) => {
    if (req.url === '/audio.js') {
      res.setHeader('Content-Type', 'application/javascript')
      res.end(fs.readFileSync(__dirname + '/audio.js'))
    } else res.end('<!doctype html><title>RTC latency</title>')
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  let browser
  try {
    browser = await chromium.launch({
      channel: 'chrome',
      headless: true,
      args: ['--autoplay-policy=no-user-gesture-required', '--disable-background-timer-throttling'],
    })
    const page = await browser.newPage()
    page.on('console', (msg) => {
      if (/^(MARK|SIZE|SETTINGS|PAINT) /.test(msg.text())) console.log(msg.text())
    })
    page.on('pageerror', (e) => console.error(e.message))
    await page.goto('http://127.0.0.1:' + server.address().port)
    await page.addScriptTag({ path: require.resolve('livekit-client') })
    await page.evaluate(measure, {
      url: 'ws://127.0.0.1:17880',
      token: process.env.RTC_TOKEN,
      kind: process.env.RTC_KIND,
      start: Number(process.env.RTC_START),
      switchQuality: !!process.env.RTC_SWITCH,
      hd: !!process.env.RTC_HD,
    })
  } finally {
    if (browser) await browser.close()
    server.close()
  }
})().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
