import { createContext } from 'react'
import { create } from 'zustand'
import { ConnectionState, RoomEvent } from 'livekit-client'

declare global {
  interface Window {
    ipc: { postMessage(message: string): void }
    nativeRoom: (events: Incoming[]) => void
  }
}

export function send(type: string, fields: object = {}) {
  window.ipc.postMessage(JSON.stringify({ type, ...fields }))
}

type User = {
  identity: string
  name: string
  metadata: string
  isSpeaking: boolean
  isMicrophoneEnabled: boolean
  screen: boolean
}
type Snapshot = {
  type: 'state'
  local: User
  peers: User[]
  guildId: string
  channelId: string
  channelName: string
  isDM: boolean
  language: string
  dark: boolean
  blocked: string[]
  manage: boolean
  lights: boolean
  metadata: string
  connected: boolean
  generation: number
  deafened: boolean
  chat: boolean
  fullscreen: boolean
  watching: string[]
}
type Incoming = Snapshot | { type: 'packet'; id: string; topic: string; bytes: string }
  | { type: 'response'; id: number; data: unknown; status: number }
type Listener = (...args: any[]) => void
type Options = { reliable?: boolean; topic: string; destinationIdentities?: string[] }

class Member implements User {
  identity = ''
  name = ''
  metadata = ''
  isSpeaking = false
  isMicrophoneEnabled = false
  screen = false
  share: { trackSid: string; identity: string; isSubscribed: boolean } | undefined

  update(user: User, watching: string[]) {
    Object.assign(this, user)
    if (!user.screen) this.share = undefined
    else {
      this.share ??= { trackSid: user.identity, identity: user.identity, isSubscribed: false }
      this.share.isSubscribed = watching.includes(this.identity)
    }
    return this
  }
  // Audio is already played by the native mixer.
  getTrackPublication() { return undefined }
}

// This is an adapter to the current native participant, never a second LiveKit connection.
class NativeRoom {
  localParticipant = Object.assign(new Member(), {
    async publishData(bytes: Uint8Array, options: Options) {
      send('publish', { topic: options.topic, bytes: btoa(String.fromCharCode(...bytes)),
        reliable: !!options.reliable, to: options.destinationIdentities || [] })
    }
  })
  remoteParticipants = new Map<string, Member>()
  state = ConnectionState.Disconnected
  metadata = ''
  private listeners = new Map<string, Set<Listener>>()
  on(event: string, fn: Listener) {
    if (!this.listeners.has(event)) this.listeners.set(event, new Set())
    this.listeners.get(event)!.add(fn)
    return this
  }
  off(event: string, fn: Listener) {
    this.listeners.get(event)?.delete(fn)
    return this
  }
  emit(event: string, ...args: unknown[]) {
    this.listeners.get(event)?.forEach(fn => fn(...args))
  }
}

const room = new NativeRoom()
export const RoomContext = createContext(room)
export const useSharedRoom = () => room
export const useStateSnapshot = create<{ current?: Snapshot }>(() => ({}))
export const useVoiceStore = create(() => ({
  isDeafened: false, isChatOpen: false, setChatOpen: (open: boolean) => send('chat', { open }),
}))
export const useFriendsStore = create(() => ({ blockedUsers: [] as { id: string }[] }))
export const useAuthStore = create(() => ({ user: { id: '' }, sessionId: 'native' }))
export function useParticipants() {
  useStateSnapshot()
  return [room.localParticipant, ...room.remoteParticipants.values()]
}
export function useTracks() {
  return useParticipants().flatMap(participant => participant.share ? [{ participant, publication: participant.share }] : [])
}
export function useGuildPermissions() {
  const allowed = useStateSnapshot(s => !!s.current?.manage)
  return { isOwner: false, isOwnerPerm: false, hasAny: () => allowed }
}
export const useChannelPermission = () => useStateSnapshot(s => !!s.current?.lights)
export const openWatchTogether = () => send('together')
export const CacheManager = new Map<string, unknown>()

// The native data channel can beat the next roster snapshot. Keep early
// presence packets briefly, but never invent a participant from packet data.
type Packet = Extract<Incoming, { type: 'packet' }>
let early: { packet: Packet; expires: number }[] = []
function deliver(packet: Packet) {
  const peer = room.remoteParticipants.get(packet.id)
  if (!peer) return false
  room.emit(RoomEvent.DataReceived, peerBytes(packet.bytes), peer, undefined, packet.topic)
  return true
}

function sync(state: Snapshot) {
  const previous = useStateSnapshot.getState().current
  if (!previous || previous.generation !== state.generation || previous.channelId !== state.channelId ||
      previous.guildId !== state.guildId || !state.connected) early = []
  room.state = state.connected ? ConnectionState.Connected : ConnectionState.Reconnecting
  room.localParticipant.update(state.local, state.watching)
  const members = new Set(state.peers.map(p => p.identity))
  for (const [id, peer] of room.remoteParticipants) {
    if (!members.has(id)) {
      room.remoteParticipants.delete(id)
      room.emit(RoomEvent.ParticipantDisconnected, peer)
    }
  }
  for (const user of state.peers) {
    const existing = room.remoteParticipants.get(user.identity)
    const peer = (existing || new Member()).update(user, state.watching)
    if (!existing) {
      room.remoteParticipants.set(user.identity, peer)
      room.emit(RoomEvent.ParticipantConnected, peer)
    }
  }
  if (room.metadata !== state.metadata) {
    room.metadata = state.metadata
    room.emit(RoomEvent.RoomMetadataChanged, room.metadata)
  }
  useAuthStore.setState({ user: { id: state.local.identity } })
  useVoiceStore.setState({ isDeafened: state.deafened, isChatOpen: state.chat })
  useFriendsStore.setState({ blockedUsers: state.blocked.map(id => ({ id })) })
  useStateSnapshot.setState({ current: state })
  if (previous && state.connected && (!previous.connected || previous.generation !== state.generation)) {
    room.emit(RoomEvent.Reconnected)
  }
  if (early.length) {
    const now = performance.now()
    early = early.filter(({ packet, expires }) => expires > now && !deliver(packet))
  }
}

let sequence = 0
const requests = new Map<number, (status: number, data: unknown) => void>()
type Config = { ticket?: string; params?: Record<string, unknown>; signal?: AbortSignal }
export function request(method: string, path: string, body?: unknown, config?: Config) {
  return new Promise<{ data: any }>((resolve, reject) => {
    const id = ++sequence
    const finish = (status: number, data: unknown) => {
      requests.delete(id)
      clearTimeout(timeout)
      config?.signal?.removeEventListener('abort', abort)
      if (status === 200) resolve({ data })
      else reject(Object.assign(new Error('Native request failed'), { response: { status, data } }))
    }
    const abort = () => finish(499, { code: 'ABORTED' })
    const timeout = setTimeout(() => finish(504, { code: 'TIMEOUT' }), 30000)
    if (config?.signal?.aborted) return abort()
    config?.signal?.addEventListener('abort', abort, { once: true })
    requests.set(id, finish)
    send('request', { id, method, path, body, params: config?.params, ticket: config?.ticket })
  })
}
export default {
  get: (path: string, config?: Config) => request('GET', path, undefined, config),
  post: (path: string, body: unknown, config?: Config) => request('POST', path, body, config),
  put: (path: string, body: unknown) => request('PUT', path, body),
  patch: (path: string, body: unknown) => request('PATCH', path, body),
}

window.nativeRoom = events => {
  for (const e of events) {
    if (e.type === 'state') sync(e)
    else if (e.type === 'response') requests.get(e.id)?.(e.status, e.data)
    else if (!deliver(e) && e.topic === 'jubbio.social-room.v1' && room.state === ConnectionState.Connected) {
      if (early.length >= 128) early.shift()
      early.push({ packet: e, expires: performance.now() + 2000 })
    }
  }
}

function peerBytes(base64: string) {
  return Uint8Array.from(atob(base64), c => c.charCodeAt(0))
}
