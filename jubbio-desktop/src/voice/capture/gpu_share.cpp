#include "gpu_video.h"
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Graphics.Capture.h>
#include <winrt/Windows.Graphics.DirectX.Direct3D11.h>
#include <windows.graphics.capture.interop.h>
#include <windows.graphics.directx.direct3d11.interop.h>

// Use the same desktop source mapping as the source picker. A DXGI output
// ordinal and a WebRTC device index need not refer to the same display.
namespace webrtc { bool GetHmonitorFromDeviceIndex(intptr_t, HMONITOR*); }

namespace jubbio::screen {
using namespace winrt::Windows::Graphics::Capture;
using namespace winrt::Windows::Graphics::DirectX;
using winrt::Windows::Graphics::SizeInt32;
using Frame = Direct3D11CaptureFrame;
using Pool = Direct3D11CaptureFramePool;
constexpr auto format = DirectXPixelFormat::B8G8R8A8UIntNormalized;

// A permission prompt must not block the first frame or the capture worker.
static void requestBorderless(const GraphicsCaptureSession& session) {
#ifdef NTDDI_WIN10_CO
    using winrt::Windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
    using winrt::Windows::Foundation::AsyncStatus;
    try {
        auto border = session.try_as<IGraphicsCaptureSession3>();
        if (!border) return;
        auto access = winrt::try_get_activation_factory<GraphicsCaptureAccess, IGraphicsCaptureAccessStatics>();
        if (!access) return;
        access.RequestAccessAsync(GraphicsCaptureAccessKind::Borderless).Completed(
            [border](auto const& op, AsyncStatus status) {
                try {
                    if (status == AsyncStatus::Completed && op.GetResults() == AppCapabilityAccessStatus::Allowed)
                        border.IsBorderRequired(false);
                } catch (winrt::hresult_error const&) {
                    // The user may have stopped sharing while consent was pending.
                }
            });
    } catch (winrt::hresult_error const&) {
        // Keep the system border if permission cannot be requested.
    }
#endif
}

struct Request {
    Size limit;
    UINT fps, bps, key, preview, high;
};
struct Picture {
    const BYTE* data;
    const BYTE* thumbnail;
    LONGLONG time;
    Size size, thumbSize;
    UINT length, key, vendor;
    UINT rateDrops, busyDrops, encodeUs, thumbStride;
};

// No shared ownership of the session. In-flight WinRT callbacks can only
// signal their own event after the session has been closed.
struct Wake {
    winrt::handle frame{CreateEventW(nullptr, FALSE, FALSE, nullptr)};
    winrt::handle closed{CreateEventW(nullptr, TRUE, FALSE, nullptr)};
    winrt::handle deadline{CreateWaitableTimerExW(nullptr,nullptr,CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,TIMER_ALL_ACCESS)};
};

static ComPtr<IDXGIAdapter1> owner(HMONITOR monitor) {
    ComPtr<IDXGIFactory1> factory;
    check_hresult(CreateDXGIFactory1(IID_PPV_ARGS(&factory)));
    for (UINT i = 0;; ++i) {
        ComPtr<IDXGIAdapter1> a;
        if (factory->EnumAdapters1(i, &a) != S_OK) break;
        for (UINT j = 0;; ++j) {
            ComPtr<IDXGIOutput> out;
            if (a->EnumOutputs(j, &out) != S_OK) break;
            DXGI_OUTPUT_DESC desc{};
            check_hresult(out->GetDesc(&desc));
            if (desc.AttachedToDesktop && desc.Monitor == monitor) return a;
        }
    }
    throw winrt::hresult_error(DXGI_ERROR_NOT_FOUND);
}

struct Preview {
    Gpu& gpu;
    Size input, output;
    std::unique_ptr<Blitter> card;
    Clock::time_point nextCard{};
    winrt::handle completed{CreateEventW(nullptr,FALSE,FALSE,nullptr)};
    ComPtr<ID3D11DeviceContext3> notify;
    // A second slot absorbs a new submission just before the previous
    // readback completes. Never block the sender or grow the queue.
    std::array<ComPtr<ID3D11Texture2D>, 2> staging;
    unsigned head = 0, pending = 0;
    bool mapped = false;
    Preview(Gpu& gpu, Size src, Size dst) : gpu(gpu), input(src), output(dst) {
        if (completed) gpu.context.As(&notify);
    }
    ~Preview() { unmap(); }
    void unmap() {
        if (!mapped) return;
        gpu.context->Unmap(staging[head].Get(), 0);
        --pending;
        head = pending ? 1 - head : 0;
        mapped = false;
    }
    void enqueue(ID3D11Texture2D* image) {
        if (pending == staging.size()) return;
        auto& target = staging[(head + pending) % staging.size()];
        if (!target) target = gpu.texture(output, DXGI_FORMAT_NV12, 0, true);
        gpu.context->CopyResource(target.Get(), image);
        // Complete the copy without waiting for the next capture or encode.
        if (notify) notify->Flush1(D3D11_CONTEXT_TYPE_ALL, completed.get());
        else gpu.context->Flush();
        ++pending;
    }
    void read(Picture& out) {
        if (!pending) return;
        D3D11_MAPPED_SUBRESOURCE map{};
        HRESULT hr = gpu.context->Map(staging[head].Get(), 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT, &map);
        if (hr == DXGI_ERROR_WAS_STILL_DRAWING) return;
        check_hresult(hr);
        // Rust converts directly into its owned I420 frame before the
        // next call on this thread. No intermediate full-frame memcpy.
        mapped = true;
        out.thumbnail = static_cast<const BYTE*>(map.pData);
        out.thumbSize = output;
        out.thumbStride = map.RowPitch;
    }
};

struct Share {
    Platform platform;
    std::shared_ptr<Wake> wake = std::make_shared<Wake>();
    GraphicsCaptureItem item{nullptr};
    Direct3D11::IDirect3DDevice winDevice{nullptr};
    Pool pool{nullptr};
    GraphicsCaptureSession session{nullptr};
    GraphicsCaptureItem::Closed_revoker closeToken;
    Pool::FrameArrived_revoker frameToken;
    std::unique_ptr<Gpu> gpu;
    std::unique_ptr<Blitter> blit;
    std::unique_ptr<Encoder> encoder;
    std::unique_ptr<Preview> preview;
    Frame frame{nullptr};
    Size source{};
    SizeInt32 poolSize{};
    size_t slot = 0;
    bool fresh = false, idr = true, disabledPreview = false;
    bool usingHigh = false, highUnavailable = false;
    UINT previewMode = 0;
    bool framePending = true;
    Clock::time_point last{}, next{}, progress = Clock::now();
    Clock::time_point origin = progress;
    Clock::time_point resizeUntil{};
    double debt = 0;
    Clock::time_point updated = origin;
    UINT lastBudget = 0;
    UINT captureFps = 0;
    UINT rateDrops = 0, busyDrops = 0;
    Clock::time_point nextRateChange{}, nextKey{};
    HWND window = nullptr;
    HMONITOR screen = nullptr;
    DWORD pid = 0;

    // Separating open from construction makes partial initialization use the same teardown.
    void open(uint64_t id, bool isWindow) {
        // The last worker can uninitialize the process's last WinRT apartment.
        // Static WinRT calls cache factories beyond that lifetime. Acquire local
        // references instead, including for the support check and frame pool.
        auto support = winrt::try_get_activation_factory<GraphicsCaptureSession, IGraphicsCaptureSessionStatics>();
        auto interop = winrt::try_get_activation_factory<GraphicsCaptureItem, IGraphicsCaptureItemInterop>();
        if (!support || !interop || !support.IsSupported() || !wake->frame || !wake->closed)
            throw winrt::hresult_error(E_NOTIMPL);
        if (isWindow) {
            window = reinterpret_cast<HWND>(uintptr_t(id));
            if (!IsWindow(window) || !GetWindowThreadProcessId(window, &pid)) throw winrt::hresult_invalid_argument();
            screen = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            check_hresult(interop->CreateForWindow(window,winrt::guid_of<GraphicsCaptureItem>(),winrt::put_abi(item)));
        } else {
            if (!webrtc::GetHmonitorFromDeviceIndex(intptr_t(id), &screen) || !screen) throw winrt::hresult_invalid_argument();
            check_hresult(interop->CreateForMonitor(screen,winrt::guid_of<GraphicsCaptureItem>(),winrt::put_abi(item)));
        }
        closeToken = item.Closed(winrt::auto_revoke, [w=wake](auto&&, auto&&) noexcept { SetEvent(w->closed.get()); });
        createDevice();
    }
    void createDevice() {
        auto pools = winrt::try_get_activation_factory<Pool, IDirect3D11CaptureFramePoolStatics2>();
        if (!pools) throw winrt::hresult_error(E_NOTIMPL);
        gpu = std::make_unique<Gpu>(owner(screen).Get());
        ComPtr<IDXGIDevice> dxgi;
        check_hresult(gpu->device.As(&dxgi));
        winrt::com_ptr<IInspectable> device;
        check_hresult(CreateDirect3D11DeviceFromDXGIDevice(dxgi.Get(), device.put()));
        winDevice = device.as<Direct3D11::IDirect3DDevice>();
        poolSize = item.Size();
        pool = pools.CreateFreeThreaded(winDevice,format,3,poolSize);
        frameToken = pool.FrameArrived(winrt::auto_revoke, [w=wake](auto&&, auto&&) noexcept { SetEvent(w->frame.get()); });
        session = pool.CreateCaptureSession(item);
        requestBorderless(session);
    }
    void paceCapture(UINT fps) {
        if (captureFps == fps) return;
#ifdef NTDDI_WIN11_GE
        // A 16ms capture minimum can miss a compositor tick when a 60Hz
        // source jitters. Allow half a frame of slack here, then pace the
        // newest frame at the actual output rate in step().
        try {
            if (auto pacing = session.try_as<IGraphicsCaptureSession5>())
                pacing.MinUpdateInterval(std::chrono::milliseconds(500 / fps));
        } catch (winrt::hresult_error const&) {
            // Older compositors may keep their default or reject live changes.
        }
#endif
        if (!captureFps) session.StartCapture();
        captureFps = fps;
    }
    ~Share() {
        closeToken.revoke();
        releaseDevice();
    }
    void releaseDevice() {
        frameToken.revoke();
        try { if (session) session.Close(); } catch (...) {}
        session = nullptr;
        frame = nullptr;
        try { if (pool) pool.Close(); } catch (...) {}
        pool = nullptr;
        preview.reset();
        encoder.reset();
        blit.reset();
        winDevice = nullptr;
        gpu.reset();
    }
    // Keep the original capture item, owner identity and media clock. Reusing
    // an enumeration index after a display reset could capture another screen.
    void recover(HRESULT error) {
        if (error != DXGI_ERROR_DEVICE_REMOVED && error != DXGI_ERROR_DEVICE_RESET &&
            error != DXGI_ERROR_DEVICE_HUNG && error != DXGI_ERROR_ACCESS_LOST &&
            error != HRESULT_FROM_WIN32(ERROR_TIMEOUT) && SUCCEEDED(gpu->device->GetDeviceRemovedReason()))
            throw winrt::hresult_error(error);
        releaseDevice();
        if (closed()) throw winrt::hresult_error(RO_E_CLOSED);
        captureFps = 0;
        framePending = idr = true;
        disabledPreview = fresh = false;
        debt = 0;
        lastBudget = 0;
        updated = progress = Clock::now();
        nextKey = nextRateChange = resizeUntil = updated;
        createDevice();
    }

    bool closed() const {
        DWORD current = 0;
        return WaitForSingleObject(wake->closed.get(), 0) == WAIT_OBJECT_0 ||
            (window && (!GetWindowThreadProcessId(window,&current) || current != pid));
    }

    void latest(const Request& req, Clock::time_point now) {
        // Bound work if the compositor is faster than the consumer.
        for (int i=0; i<3; ++i) {
            auto newest = pool.TryGetNextFrame();
            if (!newest) break;
            auto size = newest.ContentSize();
            if (size.Width < 2 || size.Height < 2) continue;
            if (poolSize.Width != size.Width || poolSize.Height != size.Height) {
                newest = nullptr;
                frame = nullptr;
                poolSize = size;
                pool.Recreate(winDevice, format, 3, size);
                // A window drag produces a new size almost every composition.
                // Reopen the MFT only after the last resize has settled.
                if (encoder) resizeUntil = Clock::now() + 120ms;
                return;
            }
            // Count replaced frames only when output was due. Superseded
            // high-refresh input above the FPS cap is normal.
            if (fresh && encoder && req.bps && now >= next && now >= resizeUntil) {
                if (debt > req.bps * 0.10) ++rateDrops;
                else if (!encoder->ready()) ++busyDrops;
            }
            frame = std::move(newest);
            source = {UINT(size.Width),UINT(size.Height)};
            fresh = true;
        }
    }
    void queuePreview(Clock::time_point now, ID3D11Texture2D* pixels, ID3D11Texture2D* submitted) {
        if (!previewMode || disabledPreview) return;
        try {
            const bool cardOnly = previewMode == 1;
            if (!preview || preview->input != source) {
                const auto size = cardOnly ? source.fit({480,270}) : blit->output;
                if (!size.w || !size.h) return;
                preview = std::make_unique<Preview>(*gpu, source, size);
                if (cardOnly) preview->card = std::make_unique<Blitter>(*gpu, source, size, 1, 1);
            }
            if (cardOnly) {
                if (now < preview->nextCard) return;
                preview->nextCard = now + 2s;
                preview->enqueue(preview->card->convert(pixels, 0));
            } else {
                preview->enqueue(submitted);
            }
        } catch (...) { disabledPreview = true; }
    }
    void configure(const Request& req, Clock::time_point now) {
        auto dst = source.fit(req.limit);
        // Reserve space for packet headers and CBR overshoot. The admission
        // guard below still charges the actual size of every access unit.
        const UINT wanted = std::max(64000u, req.bps - req.bps / 25);
        if (dst.w < 64 || dst.h < 64) throw winrt::hresult_error(E_INVALIDARG);
        const bool high = req.high && !highUnavailable;
        if (!encoder || dst != encoder->size || req.fps != encoder->fps || high != usingHigh) {
            // Do not display a queued picture from the previous preset.
            if (previewMode > 1) preview.reset();
            encoder.reset();
            blit.reset();
            if (high) {
                try {
                    encoder = std::make_unique<Encoder>(*gpu, dst, req.fps, wanted, true);
                } catch (winrt::hresult_error const&) {
                    // Some drivers reject High or require reordering. Retry once
                    // on a fresh transform; never send B-frames to passthrough.
                    highUnavailable = true;
                }
            }
            usingHigh = bool(encoder);
            if (!encoder) encoder = std::make_unique<Encoder>(*gpu, dst, req.fps, wanted);
            idr = true;
            nextKey = nextRateChange = now;
            progress = now;
            debt = 0;
        }
        if (!blit || blit->input != source || blit->output != dst) {
            blit = std::make_unique<Blitter>(*gpu,source,dst,req.fps,4);
            slot = 0;
            fresh = true;
        }
        auto& enc = *encoder;
        if (now >= nextRateChange && (wanted < enc.rate || wanted > enc.rate + enc.rate/20)) {
            // A driver can reject changes after stream start. Avoid issuing
            // another COM request on every wakeup in that case.
            const bool applied = enc.set(CODECAPI_AVEncCommonMeanBitRate,wanted);
            if (applied) enc.rate = wanted;
            nextRateChange = now + (applied ? 80ms : 500ms);
        }
    }
    // Returns one access unit at a time. Never discard an encoded reference frame.
    int step(const Request& req, Picture& out) {
        if (preview) preview->unmap();
        if (closed()) return 2;
        if (!req.fps) throw winrt::hresult_invalid_argument();
        paceCapture(req.fps);
        idr |= req.key != 0;
        const auto now = Clock::now();
        if (previewMode != req.preview) {
            previewMode = req.preview;
            preview.reset();
            disabledPreview = false;
        }
        debt = std::max(0.,debt-std::chrono::duration<double>(now-updated).count()*lastBudget);
        updated = now;
        lastBudget = req.bps;
        if (encoder && encoder->poll()) {
            progress = Clock::now();
            debt += encoder->payload.size()*8.;
            out.data = encoder->payload.data();
            out.length = UINT(encoder->payload.size());
            out.time = encoder->timestamp / 10;
            out.size = encoder->size;
            out.key = encoder->key;
            out.vendor = gpu->desc.VendorId;
            out.rateDrops = rateDrops;
            out.busyDrops = busyDrops;
            auto elapsed = std::chrono::duration_cast<std::chrono::microseconds>(progress-origin).count() - out.time;
            out.encodeUs = UINT(std::clamp<LONGLONG>(elapsed, 0, 10000000));
            return 1;
        }
        // MF may wake us multiple times per frame. Avoid going through WinRT
        // and scanning the frame pool on each encoder event.
        if (framePending || WaitForSingleObject(wake->frame.get(), 0) == WAIT_OBJECT_0) {
            framePending = false;
            latest(req, now);
        }
        if (frame && req.bps && now >= resizeUntil) {
            configure(req, now);
            if ((!encoder->outstanding.empty() || !encoder->tokens) && now-progress > 2500ms)
                throw winrt::hresult_error(HRESULT_FROM_WIN32(ERROR_TIMEOUT));
            const auto interval = std::chrono::nanoseconds(1000000000 / req.fps);
            // Coalesce simultaneous keyframe requests from multiple viewers.
            // A new encoder bypasses the cooldown to start with its own IDR.
            const bool force = idr && now >= nextKey;
            // Allow one quarter frame of compositor jitter without changing
            // the scheduled cadence or repeatedly slipping a refresh cycle.
            const bool due = force || now-last>=1s || (fresh && now+interval/4>=next);
            if (due && encoder->ready() && (force || debt<=req.bps*0.10)) {
                auto access = frame.Surface().as<::Windows::Graphics::DirectX::Direct3D11::IDirect3DDxgiInterfaceAccess>();
                ComPtr<ID3D11Texture2D> pixels;
                check_hresult(access->GetInterface(IID_PPV_ARGS(&pixels)));
                if (fresh) {
                    slot = (slot+1)%blit->surfaces.size();
                    blit->convert(pixels.Get(),slot);
                }
                const auto time = std::chrono::duration_cast<std::chrono::nanoseconds>(now-origin).count()/100;
                if (encoder->outstanding.empty()) progress = now;
                auto* submitted = blit->surfaces[slot].pixels.Get();
                encoder->submit(submitted,time,force);
                queuePreview(now, pixels.Get(), submitted);
                next = force || now > next+interval ? now+interval : next+interval;
                last = now;
                if (force) {
                    nextKey = now + 100ms;
                    idr = false;
                }
                fresh = false;
                return 0;
            }
        } else if (!req.bps) {
            idr = true;
            progress = now;
        }
        HANDLE signals[5]{wake->frame.get(),wake->closed.get()};
        DWORD count = 2;
        if (encoder) signals[count++] = encoder->notice->signal.get();
        auto deadline = Clock::time_point::max();
        // Only poll a copy when there is no encoder work due.
        if (preview && preview->pending && !disabledPreview && frame && preview->input == source) {
            try {
                preview->read(out);
                if (out.thumbnail) return 0;
                if (preview->notify) signals[count++] = preview->completed.get();
                else deadline = now + 2ms;
            } catch (...) { disabledPreview = true; }
        }
        if (frame && fresh && now >= resizeUntil && now < next && req.bps && debt<=req.bps*0.10 &&
                encoder && encoder->ready()) deadline = std::min(deadline, next);
        if (deadline != Clock::time_point::max() && wake->deadline) {
            LARGE_INTEGER due{};
            due.QuadPart = -std::max<LONGLONG>(1,std::chrono::duration_cast<std::chrono::nanoseconds>(deadline-Clock::now()).count()/100);
            if (SetWaitableTimer(wake->deadline.get(),&due,0,nullptr,nullptr,FALSE))
                signals[count++] = wake->deadline.get();
        }
        DWORD reason = WaitForMultipleObjects(count, signals, FALSE, 40);
        if (reason == WAIT_FAILED) winrt::throw_last_error();
        framePending = reason == WAIT_OBJECT_0;
        return 0;
    }
};
} // namespace jubbio::screen

using namespace jubbio::screen;
extern "C" HRESULT jubbio_share_open(uint64_t id, UINT window, Share** opened) noexcept {
    try {
        auto handle = std::make_unique<Share>();
        handle->open(id,window != 0);
        *opened = handle.release();
        return S_OK;
    } catch (...) { return winrt::to_hresult(); }
}
extern "C" int jubbio_share_next(Share* share, const Request* request, Picture* frame) noexcept {
    try {
        *frame = {};
        return share->step(*request,*frame);
    } catch (...) {
        if (share->closed()) return 2;
        return winrt::to_hresult();
    }
}
extern "C" HRESULT jubbio_share_recover(Share* share, HRESULT error) noexcept {
    try {
        if (share->closed()) return S_FALSE;
        share->recover(error);
        return S_OK;
    } catch (...) {
        if (share->closed()) return S_FALSE;
        return winrt::to_hresult();
    }
}
extern "C" void jubbio_share_close(Share* share) noexcept { delete share; }
