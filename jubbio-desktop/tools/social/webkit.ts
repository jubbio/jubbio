import { RoomPlanes, type RoomVideo } from '../../../src/components/app/server/social/roomPlanes'

// Keep at most two frames in flight. Native code waits for a newer decoded
// image, so a 5 FPS share never causes a 60 FPS copy loop.
export function webkitProjection(identity: string, host: HTMLElement,
  setVideo: (video: HTMLVideoElement | null) => void, fallback: () => void) {
  if (!(window as Window & { __jubbioPlanar?: boolean }).__jubbioPlanar) return
  const video: RoomVideo = document.createElement('video')
  const planes = new RoomPlanes()
  video.roomPlanes = planes
  video.muted = true
  video.hidden = true
  host.append(video)
  let current: AbortController | undefined
  let closed = false, shown = false
  async function read(signal: AbortSignal, url: string) {
    try {
      while (!signal.aborted) {
        const response = await fetch(url + '&width=' + planes.neededWidth, { cache: 'no-store', signal })
        if (signal.aborted) return
        if (response.status === 204) {
          await new Promise<void>(resolve => setTimeout(resolve, 16))
          continue
        }
        if (response.status !== 200) throw new Error('Room transport unavailable')
        const bytes = await response.arrayBuffer()
        if (signal.aborted) return
        if (planes.push(bytes) && !shown) {
          shown = true
          setVideo(video)
        }
      }
    } catch {
      if (signal.aborted || closed) return
      dispose()
      fallback()
    }
  }
  function visibility() {
    current?.abort()
    if (document.hidden || closed) return
    current = new AbortController()
    const id = crypto.getRandomValues(new Uint32Array(1))[0]
    const url = '/planes/' + encodeURIComponent(identity) + '?view=' + id
    for (const lane of [0, 1]) void read(current.signal, url + '&lane=' + lane)
  }
  function dispose() {
    if (closed) return
    closed = true
    document.removeEventListener('visibilitychange', visibility)
    current?.abort()
    planes.dispose()
    video.remove()
    if (shown) setVideo(null)
  }
  document.addEventListener('visibilitychange', visibility)
  visibility()
  return dispose
}
