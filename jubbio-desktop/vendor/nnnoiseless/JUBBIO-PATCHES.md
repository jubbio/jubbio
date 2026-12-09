# Jubbio RNNoise patches

Library-only copy of nnnoiseless 0.5.2 from crates.io
([upstream](https://github.com/jneem/nnnoiseless)). The model weights and BSD
license are unchanged. CLI, training, C API and dasp adapters are omitted; Jubbio
uses only the low-level 480-sample, 48 kHz `DenoiseState` API.

Changes in `src/denoise.rs`:

- Smooth upward spectral gains over roughly 100 ms for noise-only frames. The
  model's speech probability continuously shortens this to the original immediate
  opening for confident speech. Downward gains retain upstream's suppression.
- A 6 dB input-energy rise retains fast opening for 150 ms to protect unvoiced
  word onsets before the network recognizes speech.
- Apply zero gains to silence frames too. Upstream skips the network and gain
  application together, allowing unfiltered quiet noise through intermittently.
- Preserve the model state, overlap-add synthesis and original algorithmic delay.
  There is no extra whole-signal gate, frame buffer or second denoising pass.

The upstream reference tests require raw fixtures excluded from its published
crate and assume bit-identical unmodified output. They are replaced here by the
before/after regression harness below.

Regression comparison against the unmodified crates.io release:

```powershell
& .\tools\rnnoise-regression\run-windows.ps1
```

This synthesizes a local speech fixture and runs steady noise, changing noise,
silence threshold, stream restart, and normal/quiet speech checks. Noise checks
compare float output RMS, peak and frame-to-frame RMS changes before PCM
quantization. Speech checks compare energy and word onsets against upstream;
they do not replace listening tests on physical microphones.

Without Windows speech synthesis, run `cargo test --release --manifest-path
tools/rnnoise-regression/Cargo.toml` for the four fixture-free tests. Set
`RNNOISE_SPEECH_WAV` to a 48 kHz mono PCM16 WAV and pass `-- --include-ignored`
to include the speech check.
