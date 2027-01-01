# Run the small production stage check, or open a cached debug screen without Cargo.
# .\tools\windows\quick-ui.ps1
# .\tools\windows\quick-ui.ps1 -Screen Board -TargetDir C:\path\to\target
param(
    [ValidateSet("Layout", "Board", "Developer", "Fuel")]
    [string]$Screen = "Layout",
    [string]$TargetDir = $env:CARGO_TARGET_DIR,
    [string]$Config
)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
if (!$TargetDir) { $TargetDir = Join-Path $root "target" }
$TargetDir = [IO.Path]::GetFullPath($TargetDir)
if ($Screen -eq "Layout") {
    $options = @("test", "--locked", "--offline", "-p", "jubbio-gpui", "--example", "room_layout", "--target-dir", $TargetDir)
    if ($Config) { $options += @("--config", (Resolve-Path -LiteralPath $Config).Path) }
    Push-Location -LiteralPath $root
    try {
        & cargo @options
        if ($LASTEXITCODE -ne 0) { throw "Layout test failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
    return
}

# Never restore a saved account or use a real voice connection for these fixtures.
$exe = Get-Item -LiteralPath (Join-Path $TargetDir "debug/Jubbio.exe")
Write-Host "Cached debug build: $($exe.LastWriteTime) - $($exe.FullName)"
$start = [Diagnostics.ProcessStartInfo]::new()
$start.FileName = $exe.FullName
$start.WorkingDirectory = $root
$start.UseShellExecute = $false
$vars = $start.EnvironmentVariables
$vars["JUBBIO_BENCH_MANUAL"] = "1"
$vars["JUBBIO_BENCH_SECONDS"] = "600"
$vars["JUBBIO_BENCH"] = $Screen.ToLowerInvariant()
foreach ($key in "JUBBIO_VOICE_PREVIEW","JUBBIO_BENCH_ROOM_TOKEN","JUBBIO_PARITY","JUBBIO_BENCH_FIXTURE") {
    $vars.Remove($key)
}
if ($Screen -eq "Board") {
    $vars["JUBBIO_BENCH"] = "shell"
    $vars["JUBBIO_VOICE_PREVIEW"] = "tuval-board"
}
$profilePath = Join-Path $TargetDir "quick-ui"
foreach ($key in "APPDATA","LOCALAPPDATA","USERPROFILE") {
    $vars[$key] = [IO.Directory]::CreateDirectory((Join-Path $profilePath $key)).FullName
}
$preview = [Diagnostics.Process]::Start($start)
Write-Output $preview.Id
$preview.Dispose()
