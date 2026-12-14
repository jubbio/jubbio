// Included only in Windows test binaries. Count actual movie texture
// uploads, not idle animation callbacks or the publisher's chosen FPS.
(() => {
  let frames = 0, uploads = 0, pulls = 0, start, last, width, height
  let gaps = []
  const view = window.chrome.webview
  const arrived = (e) => {
    if ((e.additionalData || e.data)?.type === 'roomFrame') frames++
  }
  view.addEventListener('sharedbufferreceived', arrived)
  view.addEventListener('message', arrived)
  const fetch = window.fetch.bind(window)
  window.fetch = (url, init) => {
    if (String(url).startsWith('/frame/')) pulls++
    return fetch(url, init)
  }
  const gl = WebGL2RenderingContext.prototype
  for (const name of ['texImage2D', 'texSubImage2D']) {
    const draw = gl[name]
    gl[name] = function (...args) {
      const video = args.at(-1)
      if (video instanceof HTMLVideoElement && this.canvas.clientWidth > 400) {
        const now = performance.now()
        if (last != null) gaps.push(now - last)
        last = now
        uploads++
        width = video.videoWidth
        height = video.videoHeight
      }
      return draw.apply(this, args)
    }
  }
  window.projectionSample = (report) => {
    const now = performance.now()
    if (report) {
      const rate = n => Math.round(n * 10000 / (now - start)) / 10
      gaps.sort((a, b) => a - b)
      window.ipc.postMessage(JSON.stringify({
        type: 'projectionStats', frames, uploads, pulls, width, height,
        delivered: rate(frames), fps: rate(uploads), gap95: Math.round(gaps[Math.floor(gaps.length * 0.95)] || 0)
      }))
    }
    start = now
    last = undefined
    gaps = []
    frames = uploads = pulls = 0
  }
  window.projectionSample(false)
})()
