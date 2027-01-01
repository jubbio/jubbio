// Presentation surface for verified screen annotations. This file has no
// desktop capture, input injection, networking or handle lookup by caption.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <objidl.h>
#include <dwmapi.h>
#include <algorithm>
using std::min;
using std::max;
#include <gdiplus.h>
#include <cmath>
#include <cstdint>
#include <new>

#ifndef WDA_EXCLUDEFROMCAPTURE
#define WDA_EXCLUDEFROMCAPTURE 0x00000011
#endif

namespace webrtc { bool GetHmonitorFromDeviceIndex(intptr_t, HMONITOR*); }

extern "C" uintptr_t jubbio_ink_bind(uint64_t source, int window, DWORD* pid) noexcept {
    *pid = 0;
    if (window) {
        HWND hwnd = reinterpret_cast<HWND>(uintptr_t(source));
        if (!IsWindow(hwnd) || !GetWindowThreadProcessId(hwnd, pid) || !*pid) return 0;
        return uintptr_t(hwnd);
    }
    HMONITOR monitor = nullptr;
    if (!webrtc::GetHmonitorFromDeviceIndex(intptr_t(source), &monitor)) return 0;
    return uintptr_t(monitor);
}

namespace {
struct Vertex {
    uint16_t x, y;
    uint8_t first, alpha;
};
static_assert(sizeof(Vertex) == 6);

struct Surface {
    uintptr_t handle;
    DWORD pid;
    HWND overlay = nullptr;
    ULONG_PTR token = 0;
    HDC dc = nullptr;
    HBITMAP dib = nullptr;
    HGDIOBJ previous = nullptr;
    void* pixels = nullptr;
    SIZE allocation = {};
    RECT last = {};
    bool visible = false;

    void reset() noexcept {
        if (previous) SelectObject(dc, previous);
        if (dib) DeleteObject(dib);
        previous = nullptr;
        dib = nullptr;
        pixels = nullptr;
    }
    ~Surface() {
        reset();
        if (dc) DeleteDC(dc);
        if (overlay) DestroyWindow(overlay);
        if (token) Gdiplus::GdiplusShutdown(token);
    }
    bool init() noexcept {
        Gdiplus::GdiplusStartupInput options;
        if (Gdiplus::GdiplusStartup(&token, &options, nullptr) != Gdiplus::Ok) return false;
        dc = CreateCompatibleDC(nullptr);
        // Layered + transparent passes mouse events through even to windows
        // owned by other processes. Never request focus, capture or activation.
        overlay = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE |
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST, L"Static", L"", WS_POPUP, 0, 0, 1, 1,
            nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
        // No recursive capture and no duplicate marks on other viewers' video.
        return dc && overlay && SetWindowDisplayAffinity(overlay, WDA_EXCLUDEFROMCAPTURE);
    }
    bool target(RECT& rect) const noexcept {
        if (pid) {
            HWND hwnd = reinterpret_cast<HWND>(handle);
            DWORD current = 0;
            // Do not draw over a different app if the shared window loses
            // focus, is minimized or the OS recycles its window handle.
            if (!IsWindowVisible(hwnd) || IsIconic(hwnd) || GetForegroundWindow() != hwnd ||
                !GetWindowThreadProcessId(hwnd, &current) || current != pid) return false;
            DWORD cloaked = 0;
            if (SUCCEEDED(DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &cloaked, sizeof(cloaked))) && cloaked) return false;
            // WinRT window capture excludes the invisible resize margins.
            if (FAILED(DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &rect, sizeof(rect)))) return false;
        } else {
            MONITORINFO info{sizeof(MONITORINFO)};
            if (!GetMonitorInfoW(reinterpret_cast<HMONITOR>(handle), &info)) return false;
            rect = info.rcMonitor;
        }
        const int64_t w = int64_t(rect.right) - rect.left, h = int64_t(rect.bottom) - rect.top;
        return w >= 2 && h >= 2 && w <= 16384 && h <= 16384 && w*h <= 36'000'000;
    }
    bool allocate(LONG w, LONG h) noexcept {
        if (dib && allocation.cx >= w && allocation.cy >= h) return true;
        reset();
        // Grow in steps during a drag. Keep a hard limit on the bitmap size.
        allocation = { (w + 127) & ~127L, (h + 127) & ~127L };
        BITMAPINFO info{};
        info.bmiHeader.biSize = sizeof(info.bmiHeader);
        info.bmiHeader.biWidth = allocation.cx;
        info.bmiHeader.biHeight = -allocation.cy;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &pixels, nullptr, 0);
        if (!dib || !pixels) { reset(); return false; }
        previous = SelectObject(dc, dib);
        if (!previous || previous == HGDI_ERROR) { previous = nullptr; reset(); return false; }
        return true;
    }
    void hide() noexcept {
        if (visible) ShowWindow(overlay, SW_HIDE);
        visible = false;
    }
    bool paint(const Vertex* data, size_t count, bool dirty) {
        MSG msg;
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&msg);
        RECT r{};
        if (!data || count == 0 || count > 288*24 || !target(r)) return false;
        if (!dirty && visible && EqualRect(&r, &last)) return true;
        const LONG width = r.right-r.left, height = r.bottom-r.top;
        const auto x = [width](Vertex p) { return float(p.x) * float(width) / 65535.0f; };
        const auto y = [height](Vertex p) { return float(p.y) * float(height) / 65535.0f; };
        LONG left = width, top = height, right = 0, bottom = 0;
        for (size_t i = 0; i < count; ++i) {
            const LONG u = LONG(x(data[i])), v = LONG(y(data[i]));
            left = std::min(left, u); top = std::min(top, v);
            right = std::max(right, u); bottom = std::max(bottom, v);
        }
        left = std::max(left-7, 0L); top = std::max(top-7, 0L);
        right = std::min(right+8, width); bottom = std::min(bottom+8, height);
        SIZE size{right-left, bottom-top};
        if (!allocate(size.cx, size.cy)) return false;
        {
            Gdiplus::Bitmap image(size.cx, size.cy, allocation.cx*4, PixelFormat32bppPARGB, static_cast<BYTE*>(pixels));
            Gdiplus::Graphics g(&image);
            if (g.Clear(Gdiplus::Color(0,0,0,0)) != Gdiplus::Ok) return false;
            g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
            const float weight = std::clamp(float(std::min(width,height))/210.0f, 2.0f, 8.0f);
            for (int layer = 0; layer != 2; ++layer) {
                const float stroke = layer ? weight : weight+2;
                Gdiplus::Pen pen(Gdiplus::Color(0,0,0), stroke);
                pen.SetStartCap(Gdiplus::LineCapRound);
                pen.SetEndCap(Gdiplus::LineCapRound);
                pen.SetLineJoin(Gdiplus::LineJoinRound);
                for (size_t i = 0; i < count;) {
                    const auto a = data[i].alpha;
                    const auto color = layer ? Gdiplus::Color(a,181,255,48) : Gdiplus::Color(a,21,27,34);
                    Gdiplus::PointF path[24];
                    int n = 0;
                    do {
                        if (n >= 24) return false;
                        path[n++] = Gdiplus::PointF(x(data[i])-left, y(data[i])-top);
                        ++i;
                    } while (i < count && !data[i].first);
                    if (n == 1) {
                        Gdiplus::SolidBrush brush(color);
                        g.FillEllipse(&brush, path[0].X-stroke/2, path[0].Y-stroke/2, stroke, stroke);
                    } else {
                        pen.SetColor(color);
                        g.DrawLines(&pen, path, n);
                    }
                }
            }
        }
        POINT origin{r.left + left,r.top + top}, zero{};
        BLENDFUNCTION blend{AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
        if (!UpdateLayeredWindow(overlay, nullptr, &origin, &size, dc, &zero, 0, &blend, ULW_ALPHA)) return false;
        if (!visible) ShowWindow(overlay, SW_SHOWNOACTIVATE);
        visible = true;
        last = r;
        return true;
    }
};
} // namespace

extern "C" void* jubbio_ink_create(uintptr_t handle, DWORD pid) noexcept {
    // This dedicated thread never runs application UI or changes process DPI.
    if (!SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)) return nullptr;
    auto view = new (std::nothrow) Surface{handle, pid};
    if (view && !view->init()) { delete view; return nullptr; }
    return view;
}

extern "C" void jubbio_ink_paint(void* view, const Vertex* data, size_t count, int dirty) noexcept {
    auto surface = static_cast<Surface*>(view);
    try {
        if (!surface->paint(data, count, dirty != 0)) surface->hide();
    } catch (...) { surface->hide(); }
}

extern "C" void jubbio_ink_close(void* view) noexcept { delete static_cast<Surface*>(view); }
