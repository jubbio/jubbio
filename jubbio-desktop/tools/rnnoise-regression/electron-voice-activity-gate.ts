const modules = new WeakMap<AudioContext, Map<string, Promise<void>>>()

export function loadAudioWorkletModule(context: AudioContext, name: string, code: string): Promise<void> {
  let loaded = modules.get(context)
  if (!loaded) { loaded = new Map(); modules.set(context, loaded) }
  const existing = loaded.get(name)
  if (existing) return existing
  const url = URL.createObjectURL(new Blob([code], { type: 'application/javascript' }))
  const promise = context.audioWorklet.addModule(url).catch((error) => {
    loaded.delete(name)
    throw error
  }).finally(() => URL.revokeObjectURL(url))
  loaded.set(name, promise)
  return promise
}

// Runs on the audio thread, including while the application is in the background.
export const voiceActivityGateCode = `
class VoiceActivityGate extends AudioWorkletProcessor {
  constructor() {
    super();
    this.enabled = false;
    this.threshold = -45;
    this.hold = 0;
    this.gain = 1;
    this.port.onmessage = ({ data }) => {
      this.enabled = data.enabled;
      this.threshold = data.threshold;
    };
  }
  process(inputs, outputs) {
    const input = inputs[0];
    const output = outputs[0];
    if (!input?.length || !output?.length) return true;
    let energy = 0;
    for (const channel of input) for (const sample of channel) energy += sample * sample;
    const count = input.length * input[0].length;
    const db = 10 * Math.log10(Math.max(1e-10, energy / count));
    // A short hold and hysteresis keep syllables and word endings intact.
    if (!this.enabled || db >= this.threshold - (this.hold > 0 ? 3 : 0)) this.hold = sampleRate * 0.2;
    else this.hold = Math.max(0, this.hold - input[0].length);
    const target = !this.enabled || this.hold > 0 ? 1 : 0;
    const smoothing = Math.exp(-1 / (sampleRate * (target ? 0.0015 : 0.04)));
    for (let i = 0; i < output[0].length; i++) {
      this.gain = target + (this.gain - target) * smoothing;
      for (let ch = 0; ch < output.length; ch++) output[ch][i] = (input[ch] ?? input[0])[i] * this.gain;
    }
    return true;
  }
}
registerProcessor('jubbio-voice-activity-gate', VoiceActivityGate);
`;
