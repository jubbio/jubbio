import { useEffect, useRef } from 'react'
import { useFrame } from '@react-three/fiber'
import { Vector3 } from 'three'
import { horizontalForward, softSpatial } from '@/components/app/server/social/spatialVoiceMotion'
import type { SpatialVoice as WebSpatial } from '@/components/app/server/social/SpatialVoice'
import { send } from './bridge'
import { stageEdge } from '@/components/app/server/social/talent/plan'
import { TALENT_ENABLED } from '@/components/app/server/social/roomIds'

export function SpatialVoice({ room, enabled, roomId, local, getPose }: Parameters<typeof WebSpatial>[0]) {
  const direction = useRef(new Vector3())
  const forward = useRef({ x: 0, z: -1 })
  const last = useRef('')
  const elapsed = useRef(0)
  useEffect(() => () => {
    if (last.current) send('mix', { gains: {} })
    last.current = ''
  }, [enabled, room, roomId])
  useFrame(({ camera }, dt) => {
    if (!enabled || (elapsed.current += dt) < 0.12) return
    elapsed.current = 0
    const f = camera.getWorldDirection(direction.current)
    forward.current = horizontalForward(f.x, f.z, forward.current.x, forward.current.z)
    const listener = { x: local.current.x, z: local.current.z, fx: forward.current.x, fz: forward.current.z }
    const gains: Record<string, number> = {}
    for (const id of room.remoteParticipants.keys()) {
      const pose = getPose(id)
      if (!pose) continue
      const amplified = TALENT_ENABLED && roomId === 'talent' && (pose.z < stageEdge || pose.seat?.startsWith('jury-'))
      gains[id] = amplified ? 1 : Math.round(softSpatial(listener, pose, roomId === 'coffeehouse' ? 2.5 : 4, 0.6).gain * 100) / 100
    }
    const key = JSON.stringify(gains)
    if (key !== last.current) send('mix', { gains })
    last.current = key
  })
  return null
}
