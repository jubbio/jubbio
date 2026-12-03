#requires -Version 5.1
param(
    [string]$JubbioExe,
    [ValidateSet('auto', '10_1', 'warp')]
    [string[]]$Mode = @('auto', '10_1', 'warp'),
    [ValidateSet('chat-history', 'channel-list', 'privacy')]
    [string]$Scenario = 'chat-history',
    [ValidateRange(4, 120)]
    [int]$Seconds = 12
)

$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'This probe requires Windows.' }

# Query the Windows OpenGL driver from a hidden, real WGL context.
if (-not ('JubbioGpuProbe' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class JubbioGpuProbe
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct WindowClass
    {
        public uint Style;
        public IntPtr WindowProc;
        public int ClassExtra, WindowExtra;
        public IntPtr Instance, Icon, Cursor, Background;
        public string MenuName, ClassName;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct PixelFormat
    {
        public ushort Size, Version;
        public uint Flags;
        public byte Type, ColorBits, RedBits, RedShift, GreenBits, GreenShift, BlueBits,
            BlueShift, AlphaBits, AlphaShift, AccumBits, AccumRedBits, AccumGreenBits,
            AccumBlueBits, AccumAlphaBits, DepthBits, StencilBits, AuxBuffers, LayerType, Reserved;
        public uint LayerMask, VisibleMask, DamageMask;
    }

    private delegate IntPtr WindowProc(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern IntPtr GetModuleHandle(string name);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern IntPtr DefWindowProc(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern ushort RegisterClass(ref WindowClass windowClass);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern bool UnregisterClass(string name, IntPtr instance);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern IntPtr CreateWindowEx(uint exStyle, string className, string title, uint style, int x, int y, int width, int height, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr state);
    [DllImport("user32.dll")] private static extern bool DestroyWindow(IntPtr window);
    [DllImport("user32.dll")] private static extern IntPtr GetDC(IntPtr window);
    [DllImport("user32.dll")] private static extern int ReleaseDC(IntPtr window, IntPtr dc);
    [DllImport("gdi32.dll", SetLastError = true)] private static extern int ChoosePixelFormat(IntPtr dc, ref PixelFormat format);
    [DllImport("gdi32.dll", SetLastError = true)] private static extern bool SetPixelFormat(IntPtr dc, int index, ref PixelFormat format);
    [DllImport("opengl32.dll", SetLastError = true)] private static extern IntPtr wglCreateContext(IntPtr dc);
    [DllImport("opengl32.dll", SetLastError = true)] private static extern bool wglMakeCurrent(IntPtr dc, IntPtr context);
    [DllImport("opengl32.dll")] private static extern bool wglDeleteContext(IntPtr context);
    [DllImport("opengl32.dll")] private static extern IntPtr glGetString(uint name);

    public static string ReadOpenGl()
    {
        WindowProc callback = DefWindowProc;
        var windowClass = new WindowClass {
            Style = 0x20, // CS_OWNDC
            WindowProc = Marshal.GetFunctionPointerForDelegate(callback),
            Instance = GetModuleHandle(null),
            ClassName = "JubbioGpuProbe"
        };
        if (RegisterClass(ref windowClass) == 0)
            throw new Win32Exception(Marshal.GetLastWin32Error(), "RegisterClass failed.");

        IntPtr window = IntPtr.Zero, dc = IntPtr.Zero, context = IntPtr.Zero;
        try {
            // WS_POPUP | WS_CLIPSIBLINGS | WS_CLIPCHILDREN. The window stays hidden.
            window = CreateWindowEx(0, windowClass.ClassName, "", 0x86000000, 0, 0, 32, 32,
                IntPtr.Zero, IntPtr.Zero, windowClass.Instance, IntPtr.Zero);
            if (window == IntPtr.Zero)
                throw new Win32Exception(Marshal.GetLastWin32Error(), "CreateWindowEx failed.");
            dc = GetDC(window);
            if (dc == IntPtr.Zero)
                throw new InvalidOperationException("GetDC failed.");
            var format = new PixelFormat {
                Size = (ushort)Marshal.SizeOf(typeof(PixelFormat)), Version = 1,
                Flags = 0x25, ColorBits = 24, DepthBits = 24 // draw to window, OpenGL, double buffer
            };
            int index = ChoosePixelFormat(dc, ref format);
            if (index == 0 || !SetPixelFormat(dc, index, ref format))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "OpenGL pixel format failed.");
            context = wglCreateContext(dc);
            if (context == IntPtr.Zero || !wglMakeCurrent(dc, context))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "WGL context failed.");

            string vendor = Marshal.PtrToStringAnsi(glGetString(0x1F00));
            string renderer = Marshal.PtrToStringAnsi(glGetString(0x1F01));
            string version = Marshal.PtrToStringAnsi(glGetString(0x1F02));
            if (String.IsNullOrEmpty(version))
                throw new InvalidOperationException("OpenGL driver did not report a version.");
            return String.Format("OpenGL version={0} | renderer={1} | vendor={2}", version, renderer, vendor);
        } finally {
            if (context != IntPtr.Zero) {
                wglMakeCurrent(IntPtr.Zero, IntPtr.Zero);
                wglDeleteContext(context);
            }
            if (dc != IntPtr.Zero) ReleaseDC(window, dc);
            if (window != IntPtr.Zero) DestroyWindow(window);
            UnregisterClass(windowClass.ClassName, windowClass.Instance);
            GC.KeepAlive(callback);
        }
    }
}
'@
}

"Windows build=$([Environment]::OSVersion.Version) | logical CPUs=$([Environment]::ProcessorCount)"
try {
    Get-CimInstance Win32_Processor | ForEach-Object { "CPU $($_.Name.Trim())" }
    Get-CimInstance Win32_VideoController | ForEach-Object {
        "Display adapter=$($_.Name) | driver=$($_.DriverVersion) | mode=$($_.VideoModeDescription)"
    }
} catch {
    "Display inventory unavailable: $($_.Exception.Message)"
}
try { [JubbioGpuProbe]::ReadOpenGl() }
catch { "OpenGL probe failed: $($_.Exception.GetBaseException().Message)" }

if (-not $JubbioExe) { return }

$exe = (Resolve-Path -LiteralPath $JubbioExe).ProviderPath
$stderr = [IO.Path]::GetTempFileName()
$variables = 'JUBBIO_BENCH', 'JUBBIO_BENCH_GPU', 'JUBBIO_BENCH_SECONDS', 'JUBBIO_BENCH_MANUAL'
$original = @{}
foreach ($name in $variables) { $original[$name] = [Environment]::GetEnvironmentVariable($name) }
try {
    $env:JUBBIO_BENCH = $Scenario
    $env:JUBBIO_BENCH_SECONDS = "$Seconds"
    Remove-Item Env:JUBBIO_BENCH_MANUAL -ErrorAction SilentlyContinue
    foreach ($gpuMode in $Mode) {
        "`nJubbio benchmark scenario=$Scenario | mode=$gpuMode | duration=${Seconds}s"
        $env:JUBBIO_BENCH_GPU = $gpuMode
        Clear-Content -LiteralPath $stderr
        # Leave the app window visible. Minimized or occluded windows can throttle frame delivery.
        $process = Start-Process -FilePath $exe -RedirectStandardError $stderr -PassThru
        try {
            if (-not $process.WaitForExit(($Seconds + 30) * 1000)) {
                Stop-Process -InputObject $process -ErrorAction SilentlyContinue
                'Benchmark timed out.'
            } else {
                "Exit code=$($process.ExitCode)"
            }
            $lines = Get-Content -LiteralPath $stderr
            $lines
            if (-not ($lines -match "^bench-d3d11 mode=$gpuMode ")) {
                'The requested Direct3D mode was not confirmed. Check the startup log and Jubbio build.'
            }
            if (-not ($lines -match '^bench\[')) { 'No frame samples were recorded.' }
        } finally {
            $process.Dispose()
        }
    }
} finally {
    foreach ($name in $variables) { [Environment]::SetEnvironmentVariable($name, $original[$name]) }
    Remove-Item -LiteralPath $stderr
}
