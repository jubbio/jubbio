# Windows x64 release input, outside Cargo.lock. Return the directory for LK_CUSTOM_WEBRTC.
# Review this tag and the upstream archive digest together when updating webrtc-sys-build.
param([string]$Archive)
$ErrorActionPreference = 'Stop'
$tag = 'webrtc-a545de4'
$sha256 = '862403fcb248c7d8803487e4c22b8821c6130e89100cb9c69be95ef45ff46146'
$url = "https://github.com/livekit/rust-sdks/releases/download/$tag/webrtc-win-x64-release.zip"

# Use an empty directory outside the Cargo cache, even on a cache hit.
$base = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$work = Join-Path $base ("jubbio-rtc-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$zip = Join-Path $work 'webrtc.zip'
if ($Archive) {
    Copy-Item -LiteralPath $Archive -Destination $zip
} else {
    & curl.exe --fail --silent --show-error --location --proto '=https' --retry 2 --output $zip $url
    if ($LASTEXITCODE -ne 0) { throw "Cannot download WebRTC $tag" }
}
if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
    throw "WebRTC $tag SHA-256 mismatch. Refusing to extract this archive."
}
& tar.exe -xf $zip -C $work
if ($LASTEXITCODE -ne 0) { throw "Cannot extract WebRTC $tag" }
$root = Join-Path $work 'win-x64-release'
foreach ($file in 'lib/webrtc.lib', 'webrtc.ninja', 'desktop_capture.ninja') {
    if (-not (Test-Path -LiteralPath (Join-Path $root $file) -PathType Leaf)) {
        throw "Missing WebRTC input $file"
    }
}
Write-Host "Verified WebRTC $tag SHA-256 $sha256"
Write-Output $root
