# Windows audio policy patch

This crate is vendored from `webrtc-sys 0.3.53`. The Windows native device
implementation is copied from `webrtc-sdk/webrtc` commit `a545de4`, matching
the prebuilt WebRTC archive used by `webrtc-sys-build 0.3.21`.

Local changes:

- Rename `AudioDeviceWindowsCore` to `JubbioAudioDeviceWindowsCore` so the
  original archive symbols remain separate. The header guard is renamed too.
- Inject this device through `AudioDeviceModuleImpl` and attach its existing
  WebRTC audio buffer. Capture, playback and WebRTC APM (AEC, NS, AGC) keep the
  original pipeline; no external PCM bridge or second output stream is used.
- Select `eConsole` defaults instead of communications defaults, including
  role selections replayed by `AdmProxy`.
- Set playback category to Media and capture category to Other before
  initializing the shared WASAPI clients.
- Apply `IAudioClientDuckingControl::SetDuckingOptionsForCurrentStream(1)` on
  the actual initialized render client before playback can start. Reapplied
  after every device switch/reinitialization. This prevents this stream from
  ducking other apps; `IAudioSessionControl2::SetDuckingPreference` would only
  protect our own stream and is intentionally not used.
- Older Windows lacking this interface retain shared mode, Media/Other
  category and normal device routing, with a diagnostic warning.

No system settings, registry ducking preferences, endpoint volumes or other
process sessions are modified. Existing user device GUIDs remain supported.

When upgrading WebRTC, update these two source files from the same commit as
the binary, reapply the policy changes and run the opt-in integration probe:

```powershell
cargo test windows_non_ducking_playout_lifecycle -- --ignored --nocapture
```

The probe opens only silent output, never microphone capture. It verifies
the no-duck API succeeds on the actual stream, repeated start/stop/reinit,
and native handle cleanup. It requires audio output hardware and Windows
10 build 20348 or later. An audible multi-app check still requires listening
while joining a real room.

Original source: https://github.com/webrtc-sdk/webrtc/tree/a545de4/modules/audio_device/win

WebRTC license and patent grant are in `LICENSE` and `PATENTS` in this folder.
