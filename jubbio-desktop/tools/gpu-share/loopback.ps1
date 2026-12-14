# Run from jubbio-gpui with PowerShell 7. The tokens only work on the ephemeral test server.
param(
    [Parameter(Mandatory)] [string] $LiveKitServer,
    [Parameter(Mandatory)] [string] $TestBinary,
    [ipaddress] $MediaIP = '127.0.0.1',
    [ValidateRange(-1,64)] [int] $LoadThreads = -1,
    [ValidateRange(-1,32)] [int] $ConcurrentAdapter = -1,
    [ValidateSet('gpu','raw','simulcast','audio','ptt','publisher')] [string] $Media,
    [ValidateSet(720,1080,1440,2160)] [int] $Height = 1080,
    [ValidateSet(30,60)] [int] $Fps = 60,
    [ValidateSet('clean','jitter','loss','poor','burst','limited','narrow','recovery','spike','feedback','stress','scheduler','video-gap')] [string] $Network,
    [ValidateSet('receiver','sender')] [string] $Leg = 'receiver',
    [ValidateSet('none','all','device','relay')] [string] $SharedFixture = 'none',
    [ValidateRange(1,99999)] [int] $Seed = 17,
    [switch] $ObserveStartup,
    [switch] $NoPreview,
    [switch] $Motion,
    [switch] $SeparatePublisher,
    [switch] $Projection,
    [ValidateRange(64,20000)] [int] $VideoKbps = 12000,
    [switch] $Baseline,
    [switch] $VideoBaseline
)
$ErrorActionPreference = 'Stop'
if ($Media -and $ConcurrentAdapter -ge 0) { throw 'ConcurrentAdapter only applies to the 4K stress test' }
if ($Baseline -and $VideoBaseline) { throw 'Use only one baseline mode' }
if ($SharedFixture -ne 'none' -and $Network -ne 'scheduler') {
    throw 'Shared fixtures are only for the scheduler control experiment'
}
if ($Network -and ($Media -ne 'gpu' -or $Fps -ne 60)) {
    throw 'Network measurements require -Media gpu -Fps 60'
}
if ($Height -ne 1080 -and ($Motion -or ($Network -and $Network -ne 'clean'))) {
    throw 'The motion pattern and impaired network profiles require -Height 1080'
}
$localIps = [Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces() | ForEach-Object {
    $_.GetIPProperties().UnicastAddresses.Address.IPAddressToString
}
if ($MediaIP.AddressFamily -ne [Net.Sockets.AddressFamily]::InterNetwork -or $MediaIP.IPAddressToString -notin $localIps) {
    throw 'Use an IPv4 address assigned to this machine'
}
$secret = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
function ConvertTo-Base64Url([byte[]]$Bytes) {
    [Convert]::ToBase64String($Bytes).TrimEnd('=').Replace('+','-').Replace('/','_')
}
function New-LoopbackToken([string]$Identity) {
    $claims = @{
        iss='localtest'
        sub=$Identity
        exp=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()+180
        video=@{ roomJoin=$true; room='gpu-check'; canPublish=$true; canSubscribe=$true }
    } | ConvertTo-Json -Compress
    if ($Identity -eq 'screen:1:PA_fixture') {
        $claims = @{ iss='localtest'; sub=$Identity; exp=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()+90
            video=@{ roomJoin=$true; room='gpu-check'; canPublish=$true; canSubscribe=$false; canPublishData=$false
                canPublishSources=@('screen_share','screen_share_audio') }
        } | ConvertTo-Json -Compress -Depth 4
    }
    $header = ConvertTo-Base64Url ([Text.Encoding]::UTF8.GetBytes('{"alg":"HS256","typ":"JWT"}'))
    $body = $header + '.' + (ConvertTo-Base64Url ([Text.Encoding]::UTF8.GetBytes($claims)))
    $signature = [Security.Cryptography.HMACSHA256]::HashData(
        [Text.Encoding]::UTF8.GetBytes($secret), [Text.Encoding]::UTF8.GetBytes($body))
    return $body + '.' + (ConvertTo-Base64Url $signature)
}
function New-TestProcess([string]$Path) {
    $info = [Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Path).Path)
    $info.WorkingDirectory = (Get-Location).Path
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    return $info
}
$info = New-TestProcess $LiveKitServer
if ($Network) {
    # Generate speech in memory. No physical input, output, or system loopback.
    Add-Type -AssemblyName System.Speech
    $speaker = [System.Speech.Synthesis.SpeechSynthesizer]::new()
    $speech = [IO.MemoryStream]::new()
    try {
        $format = [System.Speech.AudioFormat.SpeechAudioFormatInfo]::new(48000,16,1)
        $speaker.SetOutputToAudioStream($speech,$format)
        $speaker.Speak(('Please turn the screen towards the window. Can you hear the quiet words clearly? Six small birds flew across the river this morning. My voice should sound clear and steady while the picture moves. ' * 2))
        $speaker.SetOutputToNull()
        [IO.File]::WriteAllBytes((Join-Path (Get-Location) 'target/net-speech.pcm'), $speech.ToArray())
    } finally {
        $speaker.Dispose()
        $speech.Dispose()
    }
}
$info.RedirectStandardError = $true
$info.RedirectStandardOutput = $true
$info.Environment['LIVEKIT_CONFIG'] = @"
port: 17880
bind_addresses: [127.0.0.1]
rtc:
  node_ip: $MediaIP
  tcp_port: 17881
  udp_port: 17882
  use_external_ip: false
  enable_loopback_candidate: true
  ips:
    includes: [$MediaIP/32]
keys:
  localtest: $secret
"@
if ($Network) {
    $info.Environment['LIVEKIT_CONFIG'] = $info.Environment['LIVEKIT_CONFIG'].Replace('tcp_port: 17881', "tcp_port: 0`n  use_ice_lite: true")
}
$server = [Diagnostics.Process]::Start($info)
$competing = $null
try {
    $errors = $server.StandardError.ReadToEndAsync()
    $output = $server.StandardOutput.ReadToEndAsync()
    for ($i=0; $i -lt 80; ++$i) {
        if ($server.HasExited) { throw 'Loopback server failed to start' }
        $socket = [Net.Sockets.TcpClient]::new()
        try { $socket.Connect('127.0.0.1',17880); break }
        catch { Start-Sleep -Milliseconds 100 }
        finally { $socket.Dispose() }
    }
    if ($i -eq 80 -or $server.HasExited) { throw 'Loopback server unavailable' }
    $testInfo = New-TestProcess $TestBinary
    [void] $testInfo.Environment.Remove('JUBBIO_TEST_PROJECTION')
    if ($Projection) {
        if ($Media -and !$Network) { throw 'Projection uses the GPU cycle test or a GPU network test' }
        $testInfo.Environment['JUBBIO_TEST_PROJECTION'] = '1'
    }
    [void] $testInfo.Environment.Remove('JUBBIO_TEST_MOTION')
    if ($Motion) {
        if (!$Network) { throw 'Motion requires the GPU network test' }
        $testInfo.Environment['JUBBIO_TEST_MOTION'] = '1'
    }
    [void] $testInfo.Environment.Remove('JUBBIO_TEST_NO_PREVIEW')
    if ($NoPreview) {
        if (!$Network) { throw 'NoPreview requires a network loopback test' }
        $testInfo.Environment['JUBBIO_TEST_NO_PREVIEW'] = '1'
    }
    [void] $testInfo.Environment.Remove('JUBBIO_TEST_LOAD_THREADS')
    if ($LoadThreads -ge 0) {
        if ($LoadThreads -ge [Environment]::ProcessorCount) { throw 'Leave at least one logical processor free' }
        $testInfo.Environment['JUBBIO_TEST_LOAD_THREADS'] = "$LoadThreads"
    }
    [void] $testInfo.Environment.Remove('JUBBIO_TEST_SCREEN_TOKEN')
    if ($SeparatePublisher -or $Media -eq 'publisher') {
        if (!$Network -and $Media -ne 'publisher') { throw 'SeparatePublisher requires the network fixture' }
        $testInfo.Environment['JUBBIO_TEST_SCREEN_TOKEN'] = New-LoopbackToken 'screen:1:PA_fixture'
    }
    $testInfo.Environment['JUBBIO_TEST_PUBLISH_TOKEN'] = New-LoopbackToken 'publisher'
    $testInfo.Environment['JUBBIO_TEST_SUBSCRIBE_TOKEN'] = New-LoopbackToken 'watcher'
    $testInfo.Arguments = 'gpu_livekit_loopback --ignored --nocapture'
    if ($Media -eq 'publisher') {
        $testInfo.Arguments = 'screen_client_lifecycle --ignored --nocapture'
    } elseif ($Media -eq 'ptt') {
        $testInfo.Arguments = 'room_ptt_duplex --ignored --nocapture'
    } elseif ($Media) {
        if (!$testInfo.Environment.ContainsKey('JUBBIO_LOW_LATENCY_VIDEO')) {
            $testInfo.Environment['JUBBIO_LOW_LATENCY_VIDEO'] = '1'
        }
        $testInfo.Arguments = 'media_livekit_loopback --ignored --nocapture'
        $testInfo.Environment['JUBBIO_TEST_MEDIA'] = $Media
        $testInfo.Environment['JUBBIO_TEST_HEIGHT'] = "$Height"
        $testInfo.Environment['JUBBIO_TEST_FPS'] = "$Fps"
        if ($Network) {
            $testInfo.Environment['JUBBIO_TEST_VIDEO_KBPS'] = "$VideoKbps"
            [void] $testInfo.Environment.Remove('JUBBIO_TEST_FIXED_AUDIO')
            [void] $testInfo.Environment.Remove('JUBBIO_TEST_FIXED_VIDEO')
            if ($Baseline -or $VideoBaseline) { $testInfo.Environment['JUBBIO_TEST_FIXED_VIDEO'] = '1' }
            [void] $testInfo.Environment.Remove('JUBBIO_AUDIO_RED_DEPTH')
            if ($Baseline) {
                $testInfo.Environment['JUBBIO_AUDIO_RED_DEPTH'] = '1'
                $testInfo.Environment['JUBBIO_TEST_FIXED_AUDIO'] = '1'
            }
            $testInfo.Arguments = 'network_livekit_loopback --ignored --nocapture'
            $testInfo.Environment['JUBBIO_TEST_NETWORK'] = $Network
            $testInfo.Environment['JUBBIO_TEST_OBSERVE_STARTUP'] = [int]$ObserveStartup.IsPresent
            $testInfo.Environment['JUBBIO_TEST_SHARED'] = $SharedFixture
            $testInfo.Environment['JUBBIO_TEST_MEDIA_IP'] = "$MediaIP"
            $testInfo.Environment['JUBBIO_TEST_LEG'] = $Leg
            $testInfo.Environment['JUBBIO_TEST_SEED'] = "$Seed"
        }
    }
    $testInfo.RedirectStandardOutput = $true
    if ($ConcurrentAdapter -ge 0) {
        if ($LoadThreads -lt 0) { throw 'Set -LoadThreads 0 or higher to run the 4K test' }
        $background = New-TestProcess "$PSScriptRoot\..\..\target\gpu-bench.exe"
        $background.Arguments = "$ConcurrentAdapter 1050 --parallel-4k"
        $competing = [Diagnostics.Process]::Start($background)
    }
    $test = [Diagnostics.Process]::Start($testInfo)
    try {
        $report = $test.StandardOutput.ReadToEndAsync()
        if (!$test.WaitForExit(120000)) { throw 'Loopback timed out' }
        $summary = $report.GetAwaiter().GetResult()
        Write-Output $summary
        if ($test.ExitCode -ne 0) { throw "Test failed ($($test.ExitCode))" }
        if ($null -ne $competing) {
            if ($competing.HasExited) { throw 'Competing encoder exited before the measurement ended' }
            if (!$competing.WaitForExit(30000) -or $competing.ExitCode -ne 0) { throw 'Competing encoder failed' }
        }
        if ($summary -notmatch 'test result: ok\. 1 passed; 0 failed;') {
            throw 'The selected executable did not run exactly one loopback test'
        }
    } finally {
        if (!$test.HasExited) { $test.Kill(); $test.WaitForExit() }
        $test.Dispose()
    }
} finally {
    if ($null -ne $competing) {
        if (!$competing.HasExited) { $competing.Kill(); $competing.WaitForExit() }
        $competing.Dispose()
    }
    if (!$server.HasExited) { $server.Kill(); $server.WaitForExit() }
    $server.Dispose()
}
