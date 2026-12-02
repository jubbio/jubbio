// The in-app video player page: the web client's `AdvancedVideoPlayer` (Video.js 10 `VideoSkin`,
// `videoPlayer.css`) built into one HTML file by `build.mjs`, so the player looks and behaves like
// the web one. `video.rs` serves it and replaces the source below.
import React, { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { VideoPlayer, VideoSkin, Video } from '@videojs/react/video'
import '@videojs/react/video/skin.css'
import '../../../src/components/app/videoPlayer.css'

const v = { src: '__VIDEO_SRC__' } // replaced by video.rs

const post = message => { try { window.ipc.postMessage(message) } catch {} }

function App() {
  const video = useRef(null)

  // The volume and the mute switch are kept between videos (a fresh page starts at full volume).
  useEffect(() => {
    const el = document.querySelector('video')
    if (!el) return
    const KEY = 'jubbio-video-volume'
    try {
      const saved = JSON.parse(localStorage.getItem(KEY) || 'null')
      if (saved && typeof saved.volume === 'number') {
        el.volume = Math.min(1, Math.max(0, saved.volume))
        el.muted = !!saved.muted
      }
    } catch {}
    const save = () => {
      try { localStorage.setItem(KEY, JSON.stringify({ volume: el.volume, muted: el.muted })) } catch {}
    }
    // the first events come from restoring the value above; only later ones are the user's
    const timer = setTimeout(() => el.addEventListener('volumechange', save), 300)
    // the picture is on its way until the first frame plays: a spinner shows over the black
    const boot = document.getElementById('boot')
    const ready = () => boot?.remove()
    el.addEventListener('playing', ready)
    el.addEventListener('loadeddata', ready)
    el.addEventListener('error', ready)
    return () => {
      clearTimeout(timer)
      el.removeEventListener('volumechange', save)
      el.removeEventListener('playing', ready)
      el.removeEventListener('loadeddata', ready)
      el.removeEventListener('error', ready)
    }
  }, [])
  useEffect(() => {
    video.current?.play?.().catch(() => {})
    // the page runs in a small window: the host grows it while an element is fullscreen
    const change = () => post(document.fullscreenElement ? 'fs:on' : 'fs:off')
    document.addEventListener('fullscreenchange', change)
    return () => document.removeEventListener('fullscreenchange', change)
  }, [])

  return (
    <div className="w-full h-full" style={{ width: '100%', height: '100%' }}>
      <VideoPlayer>
        <VideoSkin className="jubbio-video-skin" style={{ width: '100%', height: '100%', minWidth: 0, maxWidth: 'none', maxHeight: 'none', aspectRatio: 'auto' }}>
          <Video ref={video} src={v.src} playsInline preload="auto" autoPlay style={{ width: '100%', height: '100%', objectFit: 'contain' }} />
        </VideoSkin>
      </VideoPlayer>
    </div>
  )
}

createRoot(document.getElementById('root')).render(<App />)
