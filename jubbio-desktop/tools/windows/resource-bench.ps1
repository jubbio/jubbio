#requires -Version 7.0
# The benchmark uses fixture data. A manual run has no continuous scroll or
# frame-driven exit, so only stop the process we created, after the sample.
param(
    [Parameter(Mandatory)][string]$JubbioExe,
    [string]$Scenario = 'shell',
    [ValidateRange(4,120)][int]$Seconds = 10,
    [switch]$Idle,
    [switch]$Pointer,
    [switch]$Hover,
    [switch]$CycleVisibility,
    [switch]$MemoryDetail,
    [switch]$PlayAll,
    [switch]$LowPower,
    [string]$VoicePreview
)
$ErrorActionPreference = 'Stop'
if ($Hover) { $Pointer = $true }
if ($Pointer -and !$Idle) { throw 'Use -Pointer with -Idle' }
if ($CycleVisibility -and ($Idle -or $Seconds -lt 12)) { throw 'Use -CycleVisibility during automated scroll for at least 12 seconds' }
if (!('JubbioBenchWindow' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class JubbioBenchWindow {
    [DllImport("psapi.dll")]
    private static extern bool QueryWorkingSet(IntPtr process, [Out] ulong[] pages, int size);
    [DllImport("psapi.dll", CharSet = CharSet.Unicode)]
    private static extern uint GetMappedFileName(IntPtr process, IntPtr address, System.Text.StringBuilder path, int capacity);
    // Only inspect page metadata for the fixture we just launched. Never read
    // process contents, and only report file names for this process's modules.
    public static string Pages(IntPtr process, long bytes) {
        if (IntPtr.Size != 8) return "unsupported";
        var pages = new ulong[bytes / 4096 + 32768];
        if (!QueryWorkingSet(process, pages, pages.Length * 8)) return "unavailable";
        var groups = new System.Collections.Generic.Dictionary<string, long>();
        var path = new System.Text.StringBuilder(512);
        for (ulong i = 1; i <= pages[0]; i++) {
            var key = "private";
            if ((pages[i] & 0x100) != 0) {
                var address = (IntPtr)(long)(pages[i] & ~4095UL);
                key = GetMappedFileName(process, address, path, path.Capacity) == 0
                    ? "shared" : System.IO.Path.GetFileName(path.ToString());
            }
            groups.TryGetValue(key, out long total);
            groups[key] = total + 4096;
        }
        var rows = new System.Collections.Generic.List<string>();
        foreach (var pair in groups) {
            if (pair.Value >= 250000) rows.Add(pair.Key + "=" + pair.Value);
        }
        return String.Join(" ", rows);
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct ProcessMemoryCountersEx2 {
        public uint cb, pageFaults;
        public UIntPtr peakWorkingSet, workingSet, peakPaged, paged, peakNonPaged, nonPaged;
        public UIntPtr pagefile, peakPagefile, privateUsage, privateWorkingSet;
        public ulong sharedCommit;
    }
    [DllImport("psapi.dll")]
    private static extern bool GetProcessMemoryInfo(IntPtr process, ref ProcessMemoryCountersEx2 counters, uint size);
    public static ulong PrivateResident(IntPtr process) {
        var counters = new ProcessMemoryCountersEx2 { cb = (uint)Marshal.SizeOf<ProcessMemoryCountersEx2>() };
        return GetProcessMemoryInfo(process, ref counters, counters.cb) ? counters.privateWorkingSet.ToUInt64() : 0;
    }
    [DllImport("user32.dll", EntryPoint="PostMessageW")]
    public static extern bool PostMessage(IntPtr window, uint message, IntPtr keys, IntPtr position);
    [DllImport("user32.dll")]
    public static extern bool ShowWindowAsync(IntPtr window, int command);
}
'@
}

$readGpu = {
    param([int]$ProcessId)
    try {
        Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine -Filter "Name LIKE 'pid_${ProcessId}_%engtype_3D%'" |
            Where-Object { $_.Name.StartsWith("pid_${ProcessId}_") }
    } catch { Write-Warning 'GPU counters unavailable' }
}

function Measure-JubbioGpuBusy($Start, $End) {
    # Report the busiest 3D engine for this PID over the sampling interval.
    $rates = foreach ($after in $End) {
        $before = $Start | Where-Object Name -eq $after.Name | Select-Object -First 1
        if (!$before) { continue }
        $elapsed = [decimal]$after.Timestamp_Sys100NS - [decimal]$before.Timestamp_Sys100NS
        $busy = [decimal]$after.RunningTime - [decimal]$before.RunningTime
        if ($elapsed -gt 0 -and $busy -ge 0 -and $busy -le $elapsed) {
            [math]::Round(100 * $busy / $elapsed, 3)
        }
    }
    ($rates | Measure-Object -Maximum).Maximum
}

# The process working set and DXGI segment usage have different accounting.
# Keep these separate. Missing driver telemetry must not become a zero.
function Measure-JubbioPeakMB($Lines, [string]$Pattern) {
    $peak = $null
    foreach ($line in $Lines) {
        if ($line -match $Pattern) {
            $bytes = [long]$Matches[1]
            if ($null -eq $peak -or $bytes -gt $peak) { $peak = $bytes }
        }
    }
    if ($null -ne $peak) { [math]::Round($peak / 1e6, 2) }
}

$info = [Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $JubbioExe).Path)
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.RedirectStandardError = $true
$info.Environment['JUBBIO_BENCH'] = $Scenario
$info.Environment['JUBBIO_BENCH_GPU'] = 'auto'
$info.Environment['JUBBIO_BENCH_SECONDS'] = "$Seconds"
if ($LowPower) { $info.Environment['JUBBIO_UI_GPU'] = 'low-power' }
if ($Scenario -in 'media-history','voice-media') {
    if (!$Idle -or $Seconds -lt 20) { throw 'Use -Idle -Seconds 26 or longer for the full media sweep' }
    if (!$info.Environment['JUBBIO_IMAGE_CACHE']) { throw 'Set JUBBIO_IMAGE_CACHE with media-fixture.ps1 first' }
    # The application checks presence, not the string value of this flag.
    [void]$info.Environment.Remove('JUBBIO_GIF_PLAY')
    if ($PlayAll) { $info.Environment['JUBBIO_GIF_PLAY'] = '1' }
}
[void]$info.Environment.Remove('JUBBIO_VOICE_PREVIEW')
[void]$info.Environment.Remove('JUBBIO_BENCH_MANUAL')
if ($VoicePreview) { $info.Environment['JUBBIO_VOICE_PREVIEW'] = $VoicePreview }
if ($Idle) {
    $info.Environment['JUBBIO_BENCH_MANUAL'] = '1'
}
if ($Idle -or $CycleVisibility) {
    $info.Environment['JUBBIO_BENCH_SAMPLE'] = '1'
}
$process = [Diagnostics.Process]::Start($info)
$gpuJobs = @()
try {
    $log = $process.StandardError.ReadToEndAsync()
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $samples = @()
    $nextPointer = 1
    $moves = 0
    $nextDetail = 4
    $nextMemory = 1
    $visibilityStep = 0
    $window = [IntPtr]::Zero
    while (!$process.WaitForExit(100)) {
        $process.Refresh()
        if ($process.HasExited) { break }
        $samples += [pscustomobject]@{
            Time = $clock.Elapsed.TotalSeconds
            CPU = $process.TotalProcessorTime.TotalSeconds
            Working = $process.WorkingSet64
            Resident = [JubbioBenchWindow]::PrivateResident($process.Handle)
            Peak = $process.PeakWorkingSet64
            Private = $process.PrivateMemorySize64
        }
        if ($MemoryDetail -and $clock.Elapsed.TotalSeconds -ge $nextDetail) {
            $nextDetail += 10
            "bench-pages $([JubbioBenchWindow]::Pages($process.Handle, $process.WorkingSet64))"
        }
        if ($clock.Elapsed.TotalSeconds -ge $nextMemory -and ($MemoryDetail -or $Scenario -in 'media-history','voice-media')) {
            "bench-memory t=$nextMemory total=$($samples[-1].Working) private=$($samples[-1].Resident) threads=$($process.Threads.Count)"
            $nextMemory++
        }
        if ($CycleVisibility -and $visibilityStep -lt 4 -and $clock.Elapsed.TotalSeconds -ge 2 * ($visibilityStep + 1)) {
            if ($window -eq [IntPtr]::Zero) { $window = $process.MainWindowHandle }
            if ($window -ne [IntPtr]::Zero) {
                # Minimize, restore, hide and show the same test window.
                $command = @(6, 9, 0, 5)[$visibilityStep]
                if (![JubbioBenchWindow]::ShowWindowAsync($window, $command)) { throw "Window command failed ($command)" }
                $visibilityStep++
            }
        }
        if ($Pointer -and $clock.Elapsed.TotalSeconds -ge $nextPointer -and $process.MainWindowHandle -ne [IntPtr]::Zero) {
            # Only the fixture receives WM_MOUSEMOVE. Never move the system cursor.
            $position = if ($Hover) {
                # Alternate between the sidebar and the center of the view.
                (185 -shl 16) + 160 + 370 * ($moves % 2)
            } else { (100 -shl 16) + 25 + ($moves % 2) }
            if ([JubbioBenchWindow]::PostMessage($process.MainWindowHandle, 0x0200, [IntPtr]::Zero, [IntPtr]$position)) {
                $moves++
            }
            $nextPointer = $clock.Elapsed.TotalSeconds + 0.4
        }
        # A cold WMI query can take several seconds. Keep sampling memory and
        # delivering events independently of the GPU performance provider.
        if (($gpuJobs.Count -eq 0 -and $clock.Elapsed.TotalSeconds -ge 2) -or
            ($gpuJobs.Count -eq 1 -and $clock.Elapsed.TotalSeconds -ge $Seconds * 0.8)) {
            $gpuJobs += Start-ThreadJob -ScriptBlock $readGpu -ArgumentList $process.Id
        }
        if ($Idle -and $clock.Elapsed.TotalSeconds -ge $Seconds) { break }
        if ($clock.Elapsed.TotalSeconds -gt $Seconds + 15) { throw 'Benchmark timed out' }
    }
    $stopped = !$process.HasExited
    if ($stopped) { $process.Kill() }
    $process.WaitForExit()
    $lines = $log.Result -split '\r?\n'
    $lines | Where-Object { $_ -match '^bench' }
    if (!($lines -match '^bench-session') -or (!$stopped -and $process.ExitCode -ne 0) -or $samples.Count -lt 5) {
        $lines | Select-Object -Last 12
        throw "Incomplete benchmark (exit $($process.ExitCode))"
    }
    if ($Scenario -in 'voice-room','voice-media' -and !($lines -match 'joined=true participants=[23]')) {
        throw 'The UI did not observe the other LiveKit participants'
    }
    if ($Scenario -in 'media-history','voice-media' -and
        (!($lines -match 'sweep=complete') -or !($lines -match 'streams=[1-9]') -or ($lines -match 'misses=[1-9]'))) {
        throw 'Incomplete media fixture or missing test data'
    }
    if ($Pointer -and !$moves) { throw 'No pointer events delivered' }
    if ($Hover -and !(($lines -match '^bench-idle') | Select-Object -Skip 1 | Where-Object { $_ -match 'draws=[1-9]' })) {
        throw 'The test window did not redraw for hover changes after startup'
    }
    if ($CycleVisibility) {
        $periods = ($lines | Where-Object { $_ -match '^bench-idle' } | ForEach-Object {
            if ($_ -match 'draws=0 presents=0') { '0' } else { '1' }
        }) -join ''
        if ($visibilityStep -ne 4 -or $periods -notmatch '10+1+0+1') {
            throw "Expected two pauses and two restarts during visibility test, observed $periods"
        }
    }
    $gpuStart = $gpuEnd = $null
    if ($gpuJobs.Count -eq 2) {
        $gpuStart = Receive-Job -Job $gpuJobs[0] -Wait
        $gpuEnd = Receive-Job -Job $gpuJobs[1] -Wait
    }
    $peakPrivate = ($samples | Measure-Object Resident -Maximum).Maximum
    $last = $samples[-1]
    $warm = $samples | Where-Object Time -ge 2 | Select-Object -First 1
    if (!$warm -or $last.Time -le $warm.Time) { throw 'No samples after warmup' }
    $tail = $samples | Where-Object Time -ge ($last.Time - 5) | Select-Object -First 1
    [pscustomobject]@{
        Scenario = $Scenario
        Idle = [bool]$Idle
        PointerEvents = $moves
        GPU3DBusyPercent = Measure-JubbioGpuBusy $gpuStart $gpuEnd
        PeakSampledGpuLocalMB = Measure-JubbioPeakMB $lines '^bench-gpu local_bytes=Some\((\d+)\)'
        PeakSampledGpuSharedMB = Measure-JubbioPeakMB $lines '^bench-gpu .* shared_bytes=Some\((\d+)\)'
        PeakSampledPlaybackMB = Measure-JubbioPeakMB $lines '^bench-media .* buffered=(\d+)'
        Samples = $samples.Count
        PeakWorkingSetMB = [math]::Round($last.Peak / 1e6, 2)
        FinalWorkingSetMB = [math]::Round($last.Working / 1e6, 2)
        SampledPrivateWorkingSetMB = if ($last.Resident) { [math]::Round($last.Resident / 1e6, 2) }
        PeakSampledPrivateWorkingSetMB = if ($peakPrivate) { [math]::Round($peakPrivate / 1e6, 2) }
        FinalPrivateCommitMB = [math]::Round($last.Private / 1e6, 2)
        CPUPercentOfOneCore = [math]::Round(100 * ($last.CPU - $warm.CPU) / ($last.Time - $warm.Time), 2)
        Last5sCPUPercentOfOneCore = if ($tail -and $last.Time - $tail.Time -gt 4) {
            [math]::Round(100 * ($last.CPU - $tail.CPU) / ($last.Time - $tail.Time), 2)
        }
    } | ConvertTo-Json -Compress
} finally {
    if (!$process.HasExited) { $process.Kill() }
    $process.Dispose()
    if ($gpuJobs.Count) { Remove-Job -Job $gpuJobs -Force }
}
