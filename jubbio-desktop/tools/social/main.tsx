import '@/index.css'
import { useEffect } from 'react'
import { createRoot } from 'react-dom/client'
import { MemoryRouter, useLocation } from 'react-router-dom'
import i18n from '@/i18n'
import VoiceSocialRoom from '@/components/app/server/social/VoiceSocialRoom'
import CharactersDialog from '@/components/app/characters/CharactersDialog'
import { send, useStateSnapshot } from './bridge'
import { installMacPointer } from './macPointer'
import './controls.css'

if (window.jubbioMacPointer) installMacPointer(token => send('roomPointer', { token }))

function syncControls(mode: 'visible' | 'idle' | 'hidden') {
  send('controls', { mode })
}

// A press in the child WebView never reaches GPUI's outside-click listener.
window.addEventListener('pointerdown', () => send('outside'), true)

function View() {
  const state = useStateSnapshot(s => s.current)
  const connectedToHost = !!state
  useEffect(() => {
    // A snapshot alone cannot confirm that the room mounted. If the viewport
    // is missing, keep the host startup timeout armed instead of showing a blank view.
    if (!connectedToHost || !document.querySelector('.rh-viewport')) return
    // 'ready' only requests the initial snapshot. Release the native cover
    // once the room loader has content and a chance to paint it.
    let frame = 0, done = false
    const finish = () => {
      if (done) return
      done = true
      clearTimeout(fallback)
      cancelAnimationFrame(frame)
      send('presented')
    }
    // A fully clipped WebView can throttle animation frames.
    const fallback = window.setTimeout(finish, 500)
    const painted = () => {
      if (!done) frame = requestAnimationFrame(() => { frame = requestAnimationFrame(finish) })
    }
    const thumbnail = document.querySelector<HTMLImageElement>('.rh-destination img')
    if (thumbnail) void thumbnail.decode().then(painted, painted)
    else painted()
    return () => {
      done = true
      clearTimeout(fallback)
      cancelAnimationFrame(frame)
    }
  }, [connectedToHost])
  const { pathname } = useLocation()
  useEffect(() => {
    if (pathname === '/app/tasks') send('tasks')
  }, [pathname])
  useEffect(() => {
    if (state?.language) void i18n.changeLanguage(state.language)
    document.documentElement.classList.toggle('dark', state?.dark ?? true)
  }, [state?.language, state?.dark])
  if (!state) return null
  return <>
    <VoiceSocialRoom guildId={state.guildId} channelId={state.channelId}
      channelName={state.channelName} isDM={state.isDM} isFullscreen={state.fullscreen}
      onLeave={() => send('leave')} onClassic={() => send('classic')}
      onToggleFullscreen={() => send('fullscreen')} onControlsChange={syncControls} desktop />
    <CharactersDialog />
  </>
}
createRoot(document.getElementById('root')!).render(<MemoryRouter><View /></MemoryRouter>)
// Scene labels are drawn to textures only once. Load the preloaded local
// face before the first snapshot, but still start the room on a font error.
const ready = () => send('ready')
void document.fonts.load('600 13px Inter').then(ready, ready)
