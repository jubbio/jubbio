# Builds the Microsoft Store package from a release Jubbio.exe.
#
#   powershell -File tools/windows/package-appx.ps1 [-Exe path\to\Jubbio.exe] [-Out release]
#
# The version comes from Cargo.toml, so the exe must be built from the same tree.
# resources.pri is what lets Windows find the qualified icons (targetsize, unplated, lightunplated);
# without it only the 44 px logo is used, scaled up and drawn on an accent coloured plate.
param(
    [string]$Exe,
    [string]$Out
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $Exe) { $Exe = Join-Path $root 'target\release\Jubbio.exe' }
if (-not $Out) { $Out = Join-Path $root 'release' }
if (-not (Test-Path $Exe)) { throw "Jubbio.exe not found: $Exe" }

$match = Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"(\d+\.\d+\.\d+)"' | Select-Object -First 1
if (-not $match) { throw 'no version in Cargo.toml' }
$version = $match.Matches[0].Groups[1].Value
# The exe carries no usable version number, so at least refuse one built before the version bump.
if ((Get-Item $Exe).LastWriteTime -lt (Get-Item (Join-Path $root 'Cargo.toml')).LastWriteTime) {
    throw "$Exe is older than Cargo.toml: build or download the $version exe first"
}

$kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$sdk = Get-ChildItem $kits -Directory |
    Where-Object { Test-Path (Join-Path $_.FullName 'x64\makepri.exe') } |
    Sort-Object { [version]$_.Name } | Select-Object -Last 1
if (-not $sdk) { throw "no Windows SDK with makepri under $kits" }
$makepri = Join-Path $sdk.FullName 'x64\makepri.exe'
$makeappx = Join-Path $sdk.FullName 'x64\makeappx.exe'

function Invoke-Tool([string]$tool, [string[]]$arguments) {
    $log = & $tool @arguments
    if ($LASTEXITCODE -ne 0) { $log | Write-Output; throw "$(Split-Path $tool -Leaf) failed ($LASTEXITCODE)" }
}

$work = Join-Path $root "target\store-$version"
$stage = Join-Path $work 'package'
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
New-Item -ItemType Directory -Force (Join-Path $stage 'Assets') | Out-Null

$source = Join-Path $root 'packaging\windows\appx'
Copy-Item (Join-Path $source 'Assets\*.png') (Join-Path $stage 'Assets')
$manifest = [IO.File]::ReadAllText((Join-Path $source 'AppxManifest.xml.in')).Replace('@VERSION@', "$version.0")
[IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $manifest)
Copy-Item $Exe (Join-Path $stage 'Jubbio.exe')
# The Store install directory cannot create a link when sharing starts.
Copy-Item $Exe (Join-Path $stage 'JubbioShare.exe')
Copy-Item (Join-Path $root 'THIRD_PARTY_NOTICES.md') $stage
Copy-Item (Join-Path $root 'vendor\nnnoiseless\COPYING') (Join-Path $stage 'RNNoise-COPYING.txt')

# One resources.pri: the default config would split scales and languages into separate packs,
# which only work inside a bundle.
$config = Join-Path $work 'priconfig.xml'
Invoke-Tool $makepri @('createconfig', '/cf', $config, '/dq', 'en-US', '/o')
$xml = [xml](Get-Content $config -Raw)
$split = $xml.SelectSingleNode('/resources/packaging')
if ($split) { [void]$xml.resources.RemoveChild($split) }
$xml.Save($config)
Invoke-Tool $makepri @('new', '/pr', $stage, '/cf', $config, '/mn', (Join-Path $stage 'AppxManifest.xml'), '/of', (Join-Path $stage 'resources.pri'), '/o')

# Windows resolves the taskbar icon through the manifest's logical logo in the PRI.
# Checking the PNG filenames alone would also pass for a package with no usable index.
$dump = Join-Path $work 'resources.xml'
Invoke-Tool $makepri @('dump', '/if', (Join-Path $stage 'resources.pri'), '/of', $dump, '/dt', 'detailed', '/o')
$index = [xml](Get-Content -LiteralPath $dump -Raw)
$metadata = ([xml]$manifest).Package
$visuals = $metadata.Applications.Application.VisualElements
$logo = $visuals.Square44x44Logo.Replace('\', '/')
$icons = $index.SelectSingleNode("//NamedResource[@uri='ms-resource://$($metadata.Identity.Name)/Files/$logo']")
if (-not $icons -or $visuals.BackgroundColor -ne 'transparent') { throw "Invalid Store icon: $logo" }
foreach ($size in 16, 20, 24, 30, 32, 36, 40, 44, 48, 60, 64, 72, 80, 96, 256) {
    $candidates = $icons.SelectNodes("Candidate/QualifierSet[Qualifier[@name='TargetSize' and @value='$size']]")
    foreach ($form in '', 'UNPLATED', 'LIGHTUNPLATED') {
        $found = $candidates | Where-Object { [string]$_.SelectSingleNode("Qualifier[@name='AlternateForm']").value -eq $form }
        if (-not $found) { throw "Missing Store icon in resources.pri ($size px, '$form'). Run cargo run --example gen-icon -- --appx" }
    }
}

New-Item -ItemType Directory -Force $Out | Out-Null
$package = Join-Path $Out "Jubbio-$version-x64.appx"
Invoke-Tool $makeappx @('pack', '/d', $stage, '/p', $package, '/o')
$hash = (Get-FileHash $package -Algorithm SHA256).Hash.ToLower()
Set-Content -Path "$package.sha256" -Value "$hash  $(Split-Path $package -Leaf)" -Encoding ascii
Write-Output "Built $package"
