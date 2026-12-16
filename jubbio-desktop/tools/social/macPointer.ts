import { setDesktopPointer } from '@/components/app/server/social/roomPointer'
import { MAX_LOOK_DELTA } from '@/components/app/server/social/sceneInput'

declare global {
  interface Window {
    jubbioMacPointer?: boolean
    roomPointerState?: (token: number, active: boolean) => void
    roomPointerMove?: (token: number, dx: number, dy: number) => void
  }
}

// Only the macOS room host installs this adapter. Don't replace browser DOM APIs.
export function installMacPointer(send: (token: number) => void) {
  let target: HTMLCanvasElement | null = null
  let token = 0, locked = false
  let pending: number | undefined
  const change = () => document.dispatchEvent(new Event('pointerlockchange'))
  function clear() {
    window.clearTimeout(pending)
    target = null
    if (locked) {
      locked = false
      change()
    }
  }
  function release(owner?: HTMLCanvasElement) {
    if (!target || (owner && owner !== target)) return
    send(0)
    clear()
  }
  setDesktopPointer({
    active: () => locked ? target : null,
    request(canvas) {
      if (target === canvas || document.hidden || document.activeElement !== canvas) return
      release()
      target = canvas
      token = (token + 1) >>> 0 || 1
      // A hidden or detached host may never confirm. Don't block a later click.
      pending = window.setTimeout(release, 1200)
      send(token)
    },
    release,
  })
  window.roomPointerState = (id, active) => {
    if (id !== token || !target) return
    if (!active) return clear()
    if (!target.isConnected || document.activeElement !== target || document.hidden) return release()
    window.clearTimeout(pending)
    locked = true
    change()
  }
  window.roomPointerMove = (id, dx, dy) => {
    if (!locked || id !== token || !target || !Number.isFinite(dx) || !Number.isFinite(dy)) return
    // A coalesced swipe can exceed the camera's cursor-warp guard. Preserve
    // direction and fractional movement without a sudden catch-up turn.
    const peak = Math.max(Math.abs(dx), Math.abs(dy))
    if (peak > MAX_LOOK_DELTA) {
      dx = dx / peak * MAX_LOOK_DELTA
      dy = dy / peak * MAX_LOOK_DELTA
    }
    // The emote wheel gets first refusal in the capture phase.
    const event = new MouseEvent('mousemove', { bubbles: true })
    Object.defineProperties(event, { movementX: { value: dx }, movementY: { value: dy } })
    document.dispatchEvent(event)
  }
  const leave = () => release()
  const visibility = () => { if (document.hidden) release() }
  window.addEventListener('blur', leave)
  window.addEventListener('pagehide', leave)
  document.addEventListener('visibilitychange', visibility)
  return () => {
    setDesktopPointer()
    delete window.roomPointerState
    delete window.roomPointerMove
    window.removeEventListener('blur', leave)
    window.removeEventListener('pagehide', leave)
    document.removeEventListener('visibilitychange', visibility)
  }
}
