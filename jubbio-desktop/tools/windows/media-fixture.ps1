#requires -Version 7.0
# Prepare an isolated warm disk cache. Every URL gets an independent cache
# entry. The fixture never connects to a production account or CDN.
param([string]$Ffmpeg = 'ffmpeg')
$ErrorActionPreference = 'Stop'
$root = (New-Item -ItemType Directory -Force -Path "$PSScriptRoot/../../target/test-media-v1").FullName
$cache = (New-Item -ItemType Directory -Force -Path "$root/cache").FullName

function Write-JubbioBenchClip([string]$file, [string]$size, [int]$frames, [int]$offset) {
    if (Test-Path -LiteralPath "$root/$file") { return }
    $graph = "testsrc2=size=$size`:rate=15,hue=h=$offset"
    & $Ffmpeg -v error -nostdin -f lavfi -i $graph -frames:v $frames -threads 1 -y "$root/partial-$file"
    if ($LASTEXITCODE) { throw "ffmpeg failed on $file" }
    Move-Item -LiteralPath "$root/partial-$file" -Destination "$root/$file"
}
function Add-JubbioBenchImage([string]$key, [string]$file) {
    $url = "http://127.0.0.1:17889/$key"
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData(
        [Text.Encoding]::UTF8.GetBytes($url))).Substring(0,32).ToLowerInvariant()
    if (!(Test-Path -LiteralPath "$cache/$hash")) {
        Copy-Item -LiteralPath "$root/$file" -Destination "$cache/$hash"
    }
}
foreach ($n in 0..3) {
    Write-JubbioBenchClip "clip-$n.gif" '720x400' 21 ($n * 70)
    Write-JubbioBenchClip "photo-$n.jpg" '1600x900' 1 ($n * 80)
    Write-JubbioBenchClip "avatar-$n.gif" '256x256' 15 ($n * 65)
    Write-JubbioBenchClip "icon-$n.jpg" '96x96' 1 ($n * 60)
}
foreach ($n in 0..59) {
    $version = $n % 4
    if ($n -lt 24) { Add-JubbioBenchImage "icon-$n.jpg" "icon-$version.jpg" }
    if ($n -lt 30) { Add-JubbioBenchImage "avatar-$($n+100).gif" "avatar-$version.gif" }
    if (($n % 3) -eq 0) { Add-JubbioBenchImage "post-$n.gif" "clip-$version.gif" }
    if (($n % 3) -eq 1) { Add-JubbioBenchImage "post-$n.jpg" "photo-$version.jpg" }
}
return $cache
