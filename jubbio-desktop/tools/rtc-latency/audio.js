class Markers extends AudioWorkletProcessor {
  constructor(options) {
    super()
    this.start = options.processorOptions?.startFrame
    this.pos = 0
    this.crossings = 0
    this.lastSample = 0
  }
  process(inputs, outputs) {
    const dst = outputs[0][0],
      input = inputs[0]?.[0]
    for (let i = 0; i < dst.length; i++) {
      const frame = currentFrame + i
      if (this.start !== undefined) {
        const elapsed = frame - this.start,
          id = Math.floor(elapsed / 24000)
        const active = elapsed >= 0 && elapsed % 24000 < 8640
        const hz = active ? 600 + 200 * id : 200
        dst[i] = 0.21 * Math.sin((2 * Math.PI * hz * (frame % 48000)) / 48000 + 0.3)
        if (active && id !== this.last) {
          this.port.postMessage({ direction: 'tx', id, ageMs: 0 })
          this.last = id
        }
      } else if (input) {
        const v = input[i]
        if (this.pos > 0 && this.lastSample <= 0 && v > 0) this.crossings++
        this.lastSample = v
        if (++this.pos === 480) {
          const n = this.crossings,
            id = n >= 6 && n % 2 === 0 ? (n - 6) / 2 : -1
          if (id >= 0 && id === this.candidate && id !== this.last) {
            this.port.postMessage({ direction: 'rx', id, ageMs: 10 })
            this.last = id
          }
          this.candidate = id
          this.pos = 0
          this.crossings = 0
        }
      }
    }
    return true
  }
}
registerProcessor('markers', Markers)
