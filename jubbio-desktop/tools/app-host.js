// Host page of an app channel (AppChannelView.tsx + services/apps/bridgeHost.ts + protocol.ts, ported 1:1).
// The application runs in a sandboxed iframe; it talks to this page over a MessageChannel and this page forwards the
// calls to the native client (`window.ipc.postMessage`), which owns the tickets and does the requests.
(() => {
  'use strict'
  const config = window.__JB_CONFIG
  // the per-session secret stays in this closure: native drops any call without it (the app frame cannot read it)
  const secret = config.k
  delete config.k
  delete window.__JB_CONFIG
  const MAX_RPC_BYTES = 64 * 1024
  const APP_METHODS = [
    'context.get', 'rooms.list', 'rooms.create', 'rooms.join', 'rooms.leave', 'rooms.close', 'rooms.delete',
    'rooms.command', 'documents.get', 'documents.update', 'jobs.list', 'jobs.create', 'jobs.delete',
    'notifications.send', 'voice.join', 'voice.leave',
  ]
  const caps = {
    'rooms.list': 'rooms', 'rooms.create': 'rooms', 'rooms.join': 'rooms', 'rooms.leave': 'rooms',
    'rooms.close': 'rooms', 'rooms.delete': 'rooms', 'rooms.command': 'rooms',
    'documents.get': 'documents', 'documents.update': 'documents',
    'jobs.list': 'jobs', 'jobs.create': 'jobs', 'jobs.delete': 'jobs',
    'notifications.send': 'notifications', 'voice.join': 'voice', 'voice.leave': 'voice',
  }
  const allowedErrors = [
    'BAD_REQUEST', 'UNAUTHENTICATED', 'PERMISSION_DENIED', 'NOT_FOUND', 'VERSION_CONFLICT', 'RATE_LIMITED',
    'ROOM_EXPIRED', 'ROOM_FULL', 'ROOM_BUSY', 'STORAGE_LIMIT_EXCEEDED', 'TIMEOUT', 'DISPOSED',
  ]
  const trace = (...args) => post({ t: 'trace', text: args.join(' ') })
  const post = (message) => window.ipc.postMessage(JSON.stringify({ ...message, k: secret }))

  // ---- protocol.ts: isBridgeRequest -------------------------------------------------------------------------
  const isRecord = (value) =>
    typeof value === 'object' && value !== null && !Array.isArray(value) &&
    (Object.getPrototypeOf(value) === Object.prototype || Object.getPrototypeOf(value) === null)
  function isJSONPayload(value, budget, depth = 0) {
    if (++budget.nodes > 8192 || depth > 16) return false
    if (value === null || typeof value === 'boolean') return true
    if (typeof value === 'number') return Number.isFinite(value)
    if (typeof value === 'string') {
      budget.chars += value.length
      return budget.chars <= MAX_RPC_BYTES
    }
    if (Array.isArray(value)) return value.length <= 4096 && value.every((v) => isJSONPayload(v, budget, depth + 1))
    if (!isRecord(value)) return false
    return Object.entries(value).every(([key, v]) => {
      if (['__proto__', 'prototype', 'constructor'].includes(key)) return false
      budget.chars += key.length
      return budget.chars <= MAX_RPC_BYTES && isJSONPayload(v, budget, depth + 1)
    })
  }
  function isBridgeRequest(value) {
    if (!isRecord(value) || value.v !== 1 || value.type !== 'request' || typeof value.id !== 'string' || !value.id || value.id.length > 128) return false
    if (!APP_METHODS.includes(value.method) || !isRecord(value.params)) return false
    if (!isJSONPayload(value, { nodes: 0, chars: 0 })) return false
    try {
      return new TextEncoder().encode(JSON.stringify(value)).byteLength <= MAX_RPC_BYTES
    } catch {
      return false
    }
  }

  // ---- bridgeHost.ts: AppBridgeHost ------------------------------------------------------------------------
  class AppBridgeHost {
    constructor(context, rpc) {
      this.port = null
      this.disposed = false
      this.abort = new AbortController()
      this.active = new Set()
      this.count = 0
      this.windowAt = Date.now()
      this.generation = 0
      this.context = context
      this.rpc = rpc
    }
    attach(port) {
      if (this.disposed) {
        port.close()
        return false
      }
      if (this.port) {
        this.port.onmessage = null
        this.port.onmessageerror = null
        this.port.close()
        this.abort.abort()
        this.abort = new AbortController()
        this.active.clear()
      }
      ++this.generation
      this.port = port
      port.onmessage = (event) => { void this.receive(event.data) }
      port.onmessageerror = () => this.dispose()
      port.start()
      return true
    }
    send(message) {
      if (!this.disposed && this.port) this.port.postMessage(message)
    }
    async receive(input) {
      if (this.disposed || !isBridgeRequest(input) || this.active.has(input.id)) return
      const { id, method, params } = input
      const generation = this.generation
      const respond = (message) => { if (generation === this.generation) this.send(message) }
      if (Date.now() - this.windowAt > 1000) {
        this.windowAt = Date.now()
        this.count = 0
      }
      if (++this.count > 100 || this.active.size >= 32) {
        respond({ v: 1, type: 'response', id, error: { code: 'RATE_LIMITED', message: 'App request limit exceeded' } })
        return
      }
      this.active.add(id)
      try {
        const required = caps[method]
        if (required && !this.context.capabilities.includes(required))
          throw Object.assign(new Error('Capability is not granted'), { code: 'PERMISSION_DENIED' })
        const result = method === 'context.get' ? this.context : await this.rpc(method, params, this.abort.signal)
        respond({ v: 1, type: 'response', id, ...(result === undefined ? {} : { result }) })
      } catch (error) {
        const code = error && error.code
        respond({
          v: 1, type: 'response', id,
          error: {
            code: allowedErrors.includes(code || '') ? code : 'SERVICE_UNAVAILABLE',
            message: code && allowedErrors.includes(code) ? code : 'Application request failed',
          },
        })
      } finally {
        if (generation === this.generation) this.active.delete(id)
      }
    }
    event(name, data) {
      this.send({ v: 1, type: 'event', name, data })
    }
    updateContext(context) {
      this.context = context
      this.event('context.changed', context)
    }
    dispose() {
      if (this.disposed) return
      this.disposed = true
      this.abort.abort()
      if (this.port) {
        this.port.onmessage = null
        this.port.onmessageerror = null
        this.port.close()
      }
      this.port = null
      this.active.clear()
    }
  }
  function validAppHello(event, frame, origin) {
    return (
      !!frame && event.source === frame && event.origin === origin && event.data && event.data.v === 1 &&
      event.data.type === 'jubbio.app.hello' && typeof event.data.nonce === 'string' &&
      /^[a-f0-9-]{36}$/.test(event.data.nonce) && !event.ports.length
    )
  }

  // ---- native calls ------------------------------------------------------------------------------------------
  const pending = new Map()
  let sequence = 0
  const rpc = (method, params, signal) =>
    new Promise((resolve, reject) => {
      const id = 'r' + ++sequence
      pending.set(id, { resolve, reject })
      const cancel = () => {
        if (pending.delete(id)) {
          reject(Object.assign(new Error('aborted'), { code: 'DISPOSED' }))
          post({ t: 'abort', id })
        }
      }
      if (signal) {
        signal.addEventListener('abort', cancel, { once: true })
        if (signal.aborted) {
          cancel()
          return
        }
      }
      post({ t: 'rpc', id, method, params })
    })

  const host = new AppBridgeHost(config.context, rpc)
  window.__jb = {
    // the native side answers a call: `ok` with a result, else with an error code
    resolve(id, ok, payload) {
      const entry = pending.get(id)
      if (!entry) return
      pending.delete(id)
      if (ok) entry.resolve(payload)
      else entry.reject(Object.assign(new Error((payload && payload.code) || 'SERVICE_UNAVAILABLE'), { code: payload && payload.code }))
    },
    event(name, data) { host.event(name, data) },
    context(context) { host.updateContext(context) },
    dispose() { host.dispose() },
  }

  // ---- the iframe and its handshake (AppChannelView.tsx `hello`) -------------------------------------------
  const frame = document.getElementById('app')
  const entry = new URL(config.entryUrl)
  const separateOrigin = entry.protocol === 'https:' && entry.origin !== window.location.origin
  const expectedOrigin = separateOrigin ? entry.origin : 'null'
  let helloAt = 0
  let helloCount = 0
  window.addEventListener('message', (event) => {
    if (!frame.contentWindow) return
    if (!validAppHello(event, frame.contentWindow, expectedOrigin)) {
      trace('ignored message from', event.origin)
      return
    }
    if (Date.now() - helloAt > 1000) {
      helloAt = Date.now()
      helloCount = 0
    }
    if (++helloCount > 5) return
    const channel = new MessageChannel()
    if (!host.attach(channel.port1)) {
      channel.port2.close()
      return
    }
    frame.contentWindow.postMessage({ type: 'jubbio.app.port', v: 1, nonce: event.data.nonce }, expectedOrigin === 'null' ? '*' : expectedOrigin, [channel.port2])
    trace('handshake done')
    post({ t: 'attached' })
  })
  frame.addEventListener('load', () => post({ t: 'loaded' }))
  frame.setAttribute('sandbox', 'allow-scripts allow-forms' + (separateOrigin ? ' allow-same-origin' : ''))
  frame.setAttribute('referrerpolicy', 'no-referrer')
  frame.setAttribute('title', config.title || '')
  frame.src = config.entryUrl
  trace('host script started; frame sandbox =', frame.getAttribute('sandbox'), '; origin check =', expectedOrigin)
  window.addEventListener('pagehide', () => host.dispose())
})()
