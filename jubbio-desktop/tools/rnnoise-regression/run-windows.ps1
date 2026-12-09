$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$fixture = Join-Path ([IO.Path]::GetTempPath()) ('jubbio-rnnoise-' + [guid]::NewGuid() + '.wav')
$previousFixture = $env:RNNOISE_SPEECH_WAV
$speaker = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
    $format = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(48000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)
    $speaker.SetOutputToWaveFile($fixture, $format)
    $speaker.Speak('Testing microphone noise suppression. The first syllables and quiet words should remain clear. Please keep the background fan steady while I speak. One two three four five.')
    $speaker.SetOutputToNull()
    $env:RNNOISE_SPEECH_WAV = $fixture
    cargo test --offline --release --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml') -- --include-ignored --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'RNNoise regression tests failed.' }
    node (Join-Path $PSScriptRoot 'compare-electron.mjs')
    if ($LASTEXITCODE -ne 0) { throw 'Electron/Rust gate comparison failed.' }
} finally {
    $speaker.Dispose()
    $env:RNNOISE_SPEECH_WAV = $previousFixture
    Remove-Item -LiteralPath $fixture -ErrorAction SilentlyContinue
}
