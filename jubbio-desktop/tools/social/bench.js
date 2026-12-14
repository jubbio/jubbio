// Debug-only local fixture. Count actual WebGL frames, not gpui redraws or
// idle animation frame callbacks. No network, participant or account data.
(() => {
  const log = data => window.ipc.postMessage(JSON.stringify({ type: 'bench', data }))
  window.addEventListener('error', event => log({ error: event.message || event.target?.nodeName }), true)
  window.addEventListener('unhandledrejection', event => log({ rejection: String(event.reason).slice(0, 160) }))
  const rooms = ['lounge', 'camp', 'cinema', 'coffeehouse']
  let peer, roomIndex = 0
  // Check the real WebView layout without resizing the live scene. Use the
  // widest native bar (including the optional Watch action) for clearance.
  function checkDock() {
    const dock = document.querySelector('.rh-dock')
    if (!dock) return log({ error: 'missing room dock' })
    const probe = document.createElement('div')
    probe.className = 'rh-viewport'
    probe.style.cssText = 'position:fixed;left:0;top:0;height:480px;visibility:hidden;pointer-events:none'
    const overlay = document.createElement('div')
    overlay.className = 'rh-overlay'
    const copy = dock.cloneNode(true)
    overlay.append(copy)
    probe.append(overlay)
    document.getElementById('root').append(probe)
    try {
      const gaps = {}
      for (const width of [390, 560, 760, 840, 841, 925, 926, 931, 1020, 1100, 1101, 1280, 1920]) {
        probe.style.width = width + 'px'
        const rect = copy.getBoundingClientRect()
        const dx = rect.left - (width + 367) / 2
        const dy = 480 - 78 - rect.bottom
        gaps[width] = Math.floor(Math.max(dx, dy))
        if (gaps[width] < 8 || rect.right > width || rect.left < 0 || rect.width === 0)
          log({ error: 'room dock clearance', width, dx, dy })
      }
      log({ buttons: copy.querySelectorAll('button').length, gaps })
    } finally {
      probe.remove()
    }
  }
  document.addEventListener('animationstart', event => {
    if (event.animationName !== 'rh-travel') return
    const animation = event.target.getAnimations({ subtree: true }).find(a => a.animationName === 'rh-travel')
    log({ loading: rooms[roomIndex], animation: animation?.playState, easing: animation?.effect.getTiming().easing })
  })
  document.addEventListener('transitionend', event => {
    if (event.propertyName === 'opacity' && event.target.classList.contains('rh-transfer'))
      log({ ready: rooms[roomIndex], screen: [screen.width, screen.height], viewport: [innerWidth, innerHeight] })
  })
  let painted = false, frames = [], start, previous, gl, stage = 0
  const clear = WebGL2RenderingContext.prototype.clear
  WebGL2RenderingContext.prototype.clear = function(mask) {
    if (this.canvas.clientWidth > 400) {
      gl = this
      painted = true
    }
    return clear.call(this, mask)
  }
  function step(now) {
    requestAnimationFrame(step)
    if (!painted) return
    painted = false
    if (!start) {
      checkDock()
      const key = document.querySelector('.rh-hotkey')
      const family = key && getComputedStyle(key).fontFamily
      const inter = [...document.fonts].find(face => face.family === 'Inter' && face.style === 'normal')
      if (!family?.startsWith('Inter') || inter?.status !== 'loaded')
        log({ error: 'room UI font', family, status: inter?.status })
      else log({ family, weight: inter.weight, status: inter.status })
      const ext = gl.getExtension('WEBGL_debug_renderer_info')
      log({ viewport: [innerWidth,innerHeight], size: [gl.drawingBufferWidth,gl.drawingBufferHeight], gpu: ext && gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) })
      start = now
    }
    if (previous && now > previous) frames.push(now - previous)
    previous = now
    if (now - start < 3000) return
    frames.sort((a,b) => a-b)
    log({ room: rooms[roomIndex], stage, frames: frames.length, fps: Math.round(frames.length * 1000 / (now-start)), p95: frames[Math.floor(frames.length * .95)] })
    const key = (name,down) => gl.canvas.dispatchEvent(new KeyboardEvent(down ? 'keydown' : 'keyup',
      { key: name, code: 'Key'+name.toUpperCase(), bubbles: true }))
    gl.canvas.tabIndex = 0
    gl.canvas.focus()
    if (stage > 0) key(stage % 2 === 1 ? 'w' : 's', false)
    if (peer && stage === 2 && roomIndex < rooms.length - 1) {
      // Exercise the same transition as a room selection by a remote moderator.
      const room = rooms[++roomIndex]
      window.nativeRoom([{ type: 'packet', id: peer, topic: 'jubbio.social-roomtype.v1',
        bytes: btoa(JSON.stringify({ v: 1, type: 'set', t: Date.now(), room })) }])
      stage = 0
    } else {
      key(stage % 2 === 0 ? 'w' : 's', true)
      stage++
    }
    start = now
    frames = []
  }
  setTimeout(() => log({ canvases: document.querySelectorAll('canvas').length, visible: document.visibilityState,
    room: !!document.querySelector('.rh-viewport') }), 4500)
  let dispatch
  Object.defineProperty(window, 'nativeRoom', {
    configurable: true,
    set(fn) {
      dispatch = (events) => {
        const state = events.find(e => e.type === 'state')
        if (state) {
          peer = state.peers[0]?.identity
          log({ participants: state.peers.length + 1, fullscreen: state.fullscreen })
        }
        return fn(events)
      }
    },
    get() { return dispatch },
  })
  log({ loaded: true })
  requestAnimationFrame(step)
})()
