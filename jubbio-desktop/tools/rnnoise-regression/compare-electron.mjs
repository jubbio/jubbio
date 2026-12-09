// Compare the actual Electron worklet and native Rust gate, including mode changes.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const root = fileURLToPath(new URL('../../', import.meta.url));
const liveWorklet = path.join(root, '../src/services/audio/voiceActivityGate.ts');
const worklet = fs.readFileSync(fs.existsSync(liveWorklet) ? liveWorklet : new URL('./electron-voice-activity-gate.ts', import.meta.url), 'utf8');
const code = worklet.match(/voiceActivityGateCode = `([\s\S]*?)`/)[1];
let Processor;
new Function('AudioWorkletProcessor', 'registerProcessor', 'sampleRate', code)(
  class { port = {}; }, (_, klass) => { Processor = klass; }, 48_000,
);
const gate = new Processor();
const segments = [[100, 50, true], [20, 1000, true], [30, 150, true], [60, 50, true], [10, 50, false], [20, 1000, true]];
const expected = [];
for (const [frames, value, enabled] of segments) {
  gate.port.onmessage({ data: { enabled, threshold: -45 } });
  for (let f = 0; f < frames; f++) {
    for (let offset = 0; offset < 480; offset += 128) {
      const length = Math.min(128, 480 - offset);
      const output = new Float32Array(length);
      gate.process([[new Float32Array(length).fill(value / 32768)]], [[output]]);
      for (const sample of output) expected.push(Math.trunc(sample * 32768));
    }
  }
}
const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'jubbio-gate-'));
const source = path.join(temp, 'main.rs');
const exe = path.join(temp, process.platform === 'win32' ? 'gate.exe' : 'gate');
try {
  fs.writeFileSync(source, `
#[path = ${JSON.stringify(path.join(root, 'vendor/webrtc-sys/src/voice_activity_gate.rs'))}]
mod voice_activity_gate;
use std::io::Write;
fn main() {
    let mut gate = voice_activity_gate::VoiceActivityGate::new();
    let mut output = Vec::new();
    for (frames, value, enabled) in [(100,50,true),(20,1000,true),(30,150,true),(60,50,true),(10,50,false),(20,1000,true)] {
        for _ in 0..frames {
            let mut block = [value;480];
            gate.process(&mut block, enabled, -45.0);
            for sample in block { output.extend_from_slice(&sample.to_le_bytes()); }
        }
    }
    std::io::stdout().write_all(&output).unwrap();
}`);
  execFileSync('rustc', ['--edition', '2021', source, '-o', exe], { stdio: 'pipe' });
  const actual = execFileSync(exe, [], { maxBuffer: 4 * 1024 * 1024 });
  if (actual.length !== expected.length * 2) throw new Error('Different sample counts');
  let maxError = 0;
  for (let i = 0; i < expected.length; i++) maxError = Math.max(maxError, Math.abs(actual.readInt16LE(i * 2) - expected[i]));
  if (maxError > 1) throw new Error(`Electron/Rust PCM difference exceeds 1 LSB: ${maxError}`);
  console.log(`Electron/Rust gate parity: ${expected.length} samples, max difference ${maxError} PCM unit(s).`);
} finally {
  for (const name of ['main.rs', 'gate', 'gate.exe', 'gate.pdb']) {
    fs.rmSync(path.join(temp, name), { force: true });
  }
  fs.rmdirSync(temp);
}
