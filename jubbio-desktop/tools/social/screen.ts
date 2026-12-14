import { send } from './bridge'
import { webkitProjection } from './webkit'

interface FrameMessage {
  type: 'roomFrame' | 'roomReady' | 'roomFallback'
  token: number
  seq: number
  slot: number
  width: number
  height: number
  bt709: boolean
}

interface HostEvent {
  data?: FrameMessage
  additionalData?: FrameMessage
  getBuffer?: () => ArrayBuffer
}
type View = {
  addEventListener(name: string, handler: (e: HostEvent) => void): void
  removeEventListener(name: string, handler: (e: HostEvent) => void): void
  releaseBuffer(data: ArrayBuffer): void
}

function videoFrame(bytes: Uint8ClampedArray<ArrayBuffer>, width: number, height: number, format: string, time: number) {
  const matrix = format === 'I420-709' ? 'bt709' : 'smpte170m'
  return new VideoFrame(bytes, {
    format: format === 'BGRA' ? 'BGRA' : 'I420',
    codedWidth: width, codedHeight: height, timestamp: Math.round(time * 1000),
    ...(format !== 'BGRA' ? { colorSpace: { matrix, primaries: matrix, transfer: 'bt709', fullRange: false } } : {}),
  })
}

// Windows only. Each surface is mapped once. Only the small frame notification
// and its acknowledgement cross IPC on subsequent frames.
function sharedProjection(identity: string, writer: WritableStreamDefaultWriter<VideoFrame>, fallback: () => void) {
  const view = (window as Window & { chrome?: { webview?: View } }).chrome?.webview
  if (!view?.releaseBuffer || !view.addEventListener) return
  const buffers = new Map<number, ArrayBuffer>()
  let token: number | null = null
  let last = 0
  let submitted = -Infinity
  let writes = Promise.resolve()
  let closed = false
  let handshake: ReturnType<typeof setTimeout> | undefined
  const release = (data?: ArrayBuffer) => {
    if (data) view.releaseBuffer(data)
  }
  function pause() {
    clearTimeout(handshake)
    if (token !== null) send('projection', { op: 'stop', token })
    token = null
    buffers.forEach(release)
    buffers.clear()
  }
  function dispose() {
    if (closed) return
    closed = true
    document.removeEventListener('visibilitychange', visibility)
    view!.removeEventListener('message', receive)
    view!.removeEventListener('sharedbufferreceived', receive)
    pause()
  }
  function fail() {
    if (closed) return
    dispose()
    fallback()
  }
  function visibility() {
    if (document.hidden) { pause(); return }
    if (closed || token !== null) return
    token = crypto.getRandomValues(new Uint32Array(1))[0]
    last = 0
    submitted = -Infinity
    handshake = setTimeout(fail, 1200)
    send('projection', { op: 'start', token, identity })
  }
  function receive(event: HostEvent) {
    const info = event.additionalData ?? event.data
    if (!info || info.token !== token || closed) {
      if (info?.type === 'roomFrame') release(event.getBuffer?.())
      return
    }
    if (info.type === 'roomFallback') return fail()
    if (info.type === 'roomReady') { clearTimeout(handshake); return }
    if (info.type !== 'roomFrame') return
    clearTimeout(handshake)
    const { slot, width, height, seq } = info
    const ack = () => {
      if (!closed && info.token === token) send('projection', { op: 'ack', token, seq })
    }
    try {
      if (event.getBuffer) {
        release(buffers.get(slot))
        buffers.set(slot, event.getBuffer())
      }
      if (seq <= last) { ack(); return }
      const buffer = buffers.get(slot)
      if (!buffer || buffer.byteLength !== width * height * 1.5) return fail()
      last = seq
      // A burst after network jitter can contain two decoded pictures in a
      // single compositor refresh. Space only those bursts. Native code
      // holds at most two slots and never queues an older frame behind them.
      writes = writes.then(async () => {
        if (closed || info.token !== token) return
        const wait = submitted + 9 - performance.now()
        if (wait > 0.5) await new Promise<void>(resolve => setTimeout(resolve, wait))
        if (closed || info.token !== token) return
        const frame = videoFrame(new Uint8ClampedArray(buffer), width, height,
          info.bt709 ? 'I420-709' : 'I420-601', performance.now())
        submitted = performance.now()
        try { await writer.write(frame) } finally { frame.close() }
        ack()
      }).catch(() => { if (info.token === token) fail() })
    } catch { fail() }
  }
  view.addEventListener('message', receive)
  view.addEventListener('sharedbufferreceived', receive)
  document.addEventListener('visibilitychange', visibility)
  visibility()
  return dispose
}

export function bindScreenVideo(_room: unknown, publication: { identity: string } | undefined,
  host: HTMLElement | null, setVideo: (video: HTMLVideoElement | null) => void) {
  if (!publication || !host) return
  const identity = publication.identity
  send('watch', { identity })
  let legacy: (() => void) | undefined
  const startLegacy = () => { legacy = bindLegacy(identity, host, setVideo) }
  const stop = webkitProjection(identity, host, setVideo, startLegacy)
  if (!stop) startLegacy()
  return () => {
    stop?.()
    legacy?.()
    send('watch', { identity: '' })
  }
}

function bindLegacy(identity: string, host: HTMLElement, setVideo: (video: HTMLVideoElement | null) => void) {
  const video = document.createElement('video')
  video.muted = true
  video.playsInline = true
  video.autoplay = true
  video.hidden = true
  host.append(video)
  const abort = new AbortController()
  let timer: ReturnType<typeof setTimeout>
  let stamp = ''
  const generator = (window as any).MediaStreamTrackGenerator
  const track = generator && typeof VideoFrame !== 'undefined' && new generator({ kind: 'video' })
  let planar = !!track
  const writer = track?.writable.getWriter()
  const canvas = document.createElement('canvas')
  const ctx = !writer && canvas.getContext('2d')
  if (track) video.srcObject = new MediaStream([track])
  // A hidden WebView decoder can remain paused even with autoplay set.
  // Start it explicitly or the texture can keep sampling the first frame.
  video.onloadeddata = () => {
    if (video.paused) void video.play().catch(() => {})
    setVideo(video)
  }
  async function next() {
    const start = performance.now()
    try {
      if (document.hidden) return
      const response = await fetch('/frame/' + encodeURIComponent(identity) + '?last=' + stamp,
        { signal: abort.signal, cache: 'no-store', headers: planar ? { 'x-format': 'I420' } : {} })
      if (response.status !== 200) return
      const width = Number(response.headers.get('x-width'))
      const height = Number(response.headers.get('x-height'))
      const format = response.headers.get('x-format') || 'BGRA'
      const yuv = format === 'I420-709' || format === 'I420-601'
      const data = await response.arrayBuffer()
      const bytes = new Uint8ClampedArray(data)
      if (abort.signal.aborted || bytes.length !== width * height * (yuv ? 1.5 : 4)) return
      if (writer) {
        let frame: VideoFrame
        try {
          frame = videoFrame(bytes, width, height, format, start)
        } catch (e) {
          if (yuv) planar = false
          throw e
        }
        try { await writer.write(frame) } finally { frame.close() }
      } else if (ctx) {
        if (canvas.width !== width || canvas.height !== height) {
          canvas.width = width
          canvas.height = height
        }
        for (let i = 0; i < bytes.length; i += 4) {
          const b = bytes[i]
          bytes[i] = bytes[i + 2]
          bytes[i + 2] = b
        }
        ctx.putImageData(new ImageData(bytes, width, height), 0, 0)
        video.srcObject ??= canvas.captureStream(60)
      }
      stamp = response.headers.get('x-frame') || ''
    } finally {
      if (!abort.signal.aborted) timer = setTimeout(() => void next().catch(() => {}), document.hidden ? 500 : Math.max(0, 1000 / 60 - (performance.now() - start)))
    }
  }
  const pull = () => { if (!abort.signal.aborted) void next().catch(() => {}) }
  const stopShared = writer && sharedProjection(identity, writer, pull)
  if (!stopShared) pull()
  return () => {
    stopShared?.()
    video.onloadeddata = null
    abort.abort()
    clearTimeout(timer)
    writer?.close().catch(() => {})
    ;(video.srcObject as MediaStream | null)?.getTracks().forEach(t => t.stop())
    video.srcObject = null
    video.remove()
    setVideo(null)
  }
}
