// Windows screen video. All objects, including the event pump, belong to one capture worker.
#pragma once
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <d3d11_4.h>
#include <dxgi1_2.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mferror.h>
#include <codecapi.h>
#include <wmcodecdsp.h>
#include <wrl/client.h>
#include <wrl/implements.h>
#include <winrt/base.h>
#include <algorithm>
#include <array>
#include <chrono>
#include <deque>
#include <memory>
#include <vector>

namespace jubbio::screen {
using Microsoft::WRL::ComPtr;
using winrt::check_hresult;
using Clock = std::chrono::steady_clock;
using namespace std::chrono_literals;

struct Platform {
    Platform() {
        check_hresult(RoInitialize(RO_INIT_MULTITHREADED));
        HRESULT hr = MFStartup(MF_VERSION, MFSTARTUP_LITE);
        if (FAILED(hr)) { RoUninitialize(); check_hresult(hr); }
    }
    ~Platform() { MFShutdown(); RoUninitialize(); }
};

struct Size {
    UINT w, h;
    bool operator==(Size s) const { return w == s.w && h == s.h; }
    bool operator!=(Size s) const { return !(*this == s); }
    Size fit(Size cap) const {
        if (!w || !h) throw winrt::hresult_invalid_argument();
        const double scale = std::min({1., double(cap.w)/w, double(cap.h)/h});
        return {UINT(w*scale + 1e-6) & ~1u, UINT(h*scale + 1e-6) & ~1u};
    }
};

struct Gpu {
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<ID3D11VideoDevice> video;
    ComPtr<ID3D11VideoContext> processor;
    DXGI_ADAPTER_DESC1 desc{};

    explicit Gpu(IDXGIAdapter1* adapter) {
        check_hresult(adapter->GetDesc1(&desc));
        check_hresult(D3D11CreateDevice(adapter, D3D_DRIVER_TYPE_UNKNOWN, nullptr,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            nullptr, 0, D3D11_SDK_VERSION, &device, nullptr, &context));
        ComPtr<ID3D11Multithread> threading;
        check_hresult(context.As(&threading));
        threading->SetMultithreadProtected(TRUE);
        check_hresult(device.As(&video));
        check_hresult(context.As(&processor));
    }

    ComPtr<ID3D11Texture2D> texture(Size s, DXGI_FORMAT format, UINT bind, bool read = false) {
        D3D11_TEXTURE2D_DESC d{};
        d.Width = s.w; d.Height = s.h; d.ArraySize = d.MipLevels = d.SampleDesc.Count = 1;
        d.Format = format; d.BindFlags = bind;
        d.Usage = read ? D3D11_USAGE_STAGING : D3D11_USAGE_DEFAULT;
        d.CPUAccessFlags = read ? D3D11_CPU_ACCESS_READ : 0;
        ComPtr<ID3D11Texture2D> t;
        check_hresult(device->CreateTexture2D(&d, nullptr, &t));
        return t;
    }
};

// D3D scales and converts in one pass. A texture stays leased until its matching
// encoded sample has been consumed. A preview has a separate, small staging surface.
struct Blitter {
    struct Surface {
        ComPtr<ID3D11Texture2D> pixels;
        ComPtr<ID3D11VideoProcessorOutputView> view;
    };
    Gpu& gpu;
    ComPtr<ID3D11VideoProcessorEnumerator> formats;
    ComPtr<ID3D11VideoProcessor> op;
    Size input, output;
    std::vector<Surface> surfaces;
    Blitter(Gpu& g, Size src, Size dst, UINT fps, UINT count) : gpu(g), input(src), output(dst), surfaces(count) {
        D3D11_VIDEO_PROCESSOR_CONTENT_DESC cfg{};
        cfg.InputFrameFormat = D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE;
        cfg.InputWidth = src.w; cfg.InputHeight = src.h;
        cfg.OutputWidth = dst.w; cfg.OutputHeight = dst.h;
        cfg.InputFrameRate = cfg.OutputFrameRate = {fps, 1};
        cfg.Usage = D3D11_VIDEO_USAGE_PLAYBACK_NORMAL;
        check_hresult(gpu.video->CreateVideoProcessorEnumerator(&cfg, &formats));
        check_hresult(gpu.video->CreateVideoProcessor(formats.Get(), 0, &op));
        auto v = gpu.processor.Get();
        v->VideoProcessorSetStreamAutoProcessingMode(op.Get(), 0, FALSE);
        v->VideoProcessorSetStreamFrameFormat(op.Get(), 0, cfg.InputFrameFormat);
        RECT from{0, 0, LONG(src.w), LONG(src.h)}, to{0, 0, LONG(dst.w), LONG(dst.h)};
        v->VideoProcessorSetStreamSourceRect(op.Get(), 0, TRUE, &from);
        v->VideoProcessorSetStreamDestRect(op.Get(), 0, TRUE, &to);
        v->VideoProcessorSetOutputTargetRect(op.Get(), TRUE, &to);
        // Windows desktops are full-range RGB. Carry the same limited-range
        // BT.709 interpretation through the processor, encoder and preview.
        ComPtr<ID3D11VideoContext1> color;
        if (SUCCEEDED(gpu.processor.As(&color))) {
            color->VideoProcessorSetStreamColorSpace1(op.Get(), 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            color->VideoProcessorSetOutputColorSpace1(op.Get(), DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
        } else {
            D3D11_VIDEO_PROCESSOR_COLOR_SPACE rgb{}, yuv{};
            rgb.Nominal_Range = D3D11_VIDEO_PROCESSOR_NOMINAL_RANGE_0_255;
            yuv.YCbCr_Matrix = 1;
            yuv.Nominal_Range = D3D11_VIDEO_PROCESSOR_NOMINAL_RANGE_16_235;
            v->VideoProcessorSetStreamColorSpace(op.Get(), 0, &rgb);
            v->VideoProcessorSetOutputColorSpace(op.Get(), &yuv);
        }
        for (auto& surface : surfaces) {
            surface.pixels = gpu.texture(dst, DXGI_FORMAT_NV12, D3D11_BIND_RENDER_TARGET);
            D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC view{};
            view.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2D;
            check_hresult(gpu.video->CreateVideoProcessorOutputView(surface.pixels.Get(), formats.Get(), &view, &surface.view));
        }
    }
    ID3D11Texture2D* convert(ID3D11Texture2D* frame, size_t index) {
        D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC desc{};
        desc.ViewDimension = D3D11_VPIV_DIMENSION_TEXTURE2D;
        ComPtr<ID3D11VideoProcessorInputView> view;
        check_hresult(gpu.video->CreateVideoProcessorInputView(frame, formats.Get(), &desc, &view));
        D3D11_VIDEO_PROCESSOR_STREAM stream{};
        stream.Enable = TRUE;
        stream.pInputSurface = view.Get();
        auto& surface = surfaces.at(index);
        check_hresult(gpu.processor->VideoProcessorBlt(op.Get(), surface.view.Get(), 0, 1, &stream));
        return surface.pixels.Get();
    }
};

struct Candidates {
    IMFActivate** list = nullptr;
    UINT32 count = 0;
    ~Candidates() {
        for (UINT i = 0; i < count; ++i) list[i]->Release();
        CoTaskMemFree(list);
    }
    ComPtr<IMFActivate> find(const DXGI_ADAPTER_DESC1& adapter) {
        ComPtr<IMFAttributes> attributes;
        check_hresult(MFCreateAttributes(&attributes, 1));
        check_hresult(attributes->SetBlob(MFT_ENUM_ADAPTER_LUID, reinterpret_cast<const BYTE*>(&adapter.AdapterLuid), sizeof(LUID)));
        MFT_REGISTER_TYPE_INFO in{MFMediaType_Video, MFVideoFormat_NV12}, out{MFMediaType_Video, MFVideoFormat_H264};
        check_hresult(MFTEnum2(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            &in, &out, attributes.Get(), &list, &count));
        wchar_t wanted[24];
        swprintf_s(wanted, L"VEN_%04X", adapter.VendorId);
        for (UINT i = 0; i < count; ++i) {
            wchar_t vendor[80]{};
            if (SUCCEEDED(list[i]->GetString(MFT_ENUM_HARDWARE_VENDOR_ID_Attribute, vendor, 80, nullptr))
                && !_wcsicmp(wanted, vendor)) return list[i];
        }
        throw winrt::hresult_error(MF_E_TOPO_CODEC_NOT_FOUND);
    }
};

struct Activation {
    ComPtr<IMFActivate> handle;
    ~Activation() { if (handle) handle->ShutdownObject(); }
};

// One outstanding BeginGetEvent. The MF work queue owns this callback until Invoke
// returns. It never retains the encoder, the event generator or a worker pointer.
struct Notification final : Microsoft::WRL::RuntimeClass<
        Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>, IMFAsyncCallback> {
    winrt::handle signal{CreateEventW(nullptr, TRUE, FALSE, nullptr)};
    ComPtr<IMFAsyncResult> result;
    HRESULT STDMETHODCALLTYPE GetParameters(DWORD*, DWORD*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE Invoke(IMFAsyncResult* completed) override {
        result = completed;
        SetEvent(signal.get());
        return S_OK;
    }
};

// Rust consumes the access unit synchronously before the next poll. Keep the
// returned MF buffer alive and locked just for that interval, including errors.
struct AccessUnit {
    ComPtr<IMFMediaBuffer> owner;
    BYTE* bytes = nullptr;
    DWORD count = 0;
    void release() noexcept {
        if (bytes) owner->Unlock();
        bytes = nullptr;
        count = 0;
        owner.Reset();
    }
    ~AccessUnit() { release(); }
    void acquire(IMFSample* sample) {
        DWORD parts;
        check_hresult(sample->GetBufferCount(&parts));
        if (parts == 1) check_hresult(sample->GetBufferByIndex(0, &owner));
        else check_hresult(sample->ConvertToContiguousBuffer(&owner));
        check_hresult(owner->Lock(&bytes, nullptr, &count));
        if (!bytes || count < 5 || count > 32u*1024*1024) throw winrt::hresult_error(E_UNEXPECTED);
    }
    const BYTE* data() const { return bytes; }
    DWORD size() const { return count; }
    BYTE operator[](size_t i) const { return bytes[i]; }
};

struct Encoder {
    ComPtr<IMFDXGIDeviceManager> manager;
    Activation activation;
    ComPtr<IMFTransform> transform;
    ComPtr<IMFMediaEventGenerator> events;
    ComPtr<Notification> notice = Microsoft::WRL::Make<Notification>();
    ComPtr<ICodecAPI> api;
    MFT_OUTPUT_STREAM_INFO info{};
    UINT tokens = 0, rate = 0, fps;
    Size size;
    std::deque<LONGLONG> outstanding;
    ComPtr<IMFMediaBuffer> outputStorage;
    AccessUnit payload;
    LONGLONG timestamp = 0;
    bool key = false;
    bool set(const GUID& setting, UINT value) {
        VARIANT v{};
        v.vt = VT_UI4; v.ulVal = value;
        return SUCCEEDED(api->SetValue(&setting, &v));
    }

    Encoder(Gpu& gpu, Size dst, UINT hz, UINT bitrate, bool high = false) : rate(bitrate), fps(hz), size(dst) {
        activation.handle = Candidates{}.find(gpu.desc);
        check_hresult(activation.handle->ActivateObject(IID_PPV_ARGS(&transform)));
        ComPtr<IMFAttributes> a;
        check_hresult(transform->GetAttributes(&a));
        check_hresult(a->SetUINT32(MF_TRANSFORM_ASYNC_UNLOCK, TRUE));
        a->SetUINT32(MF_LOW_LATENCY, TRUE);
        UINT reset = 0;
        check_hresult(MFCreateDXGIDeviceManager(&reset, &manager));
        check_hresult(manager->ResetDevice(gpu.device.Get(), reset));
        check_hresult(transform->ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, reinterpret_cast<ULONG_PTR>(manager.Get())));
        check_hresult(transform.As(&events));
        check_hresult(transform.As(&api));
        VARIANT low{};
        low.vt = VT_BOOL; low.boolVal = VARIANT_TRUE;
        api->SetValue(&CODECAPI_AVLowLatencyMode, &low);
        set(CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_CBR);
        set(CODECAPI_AVEncCommonMeanBitRate, bitrate);
        // At text-sharing rates let sporadic document updates use more bits.
        if (fps <= 10) set(CODECAPI_AVEncCommonBufferSize, bitrate / 16); // 500 ms, H264 uses bytes
        // The NVIDIA MFT's default CBR buffer allows large scene changes
        // to exhaust several hundred ms of the sender budget. Size the buffer
        // for motion, independent of the transient WebRTC startup estimate.
        // 50,000 bytes = 50 ms at 8 Mbps. Leave low-rate audio protection alone.
        if (gpu.desc.VendorId == 0x10de && fps >= 50 && size.h >= 720) {
            const auto bytes = 50000ull * size.w * size.h / (1920 * 1080);
            set(CODECAPI_AVEncCommonBufferSize, UINT(std::min(bytes, 125000ull)));
        }
        set(CODECAPI_AVEncMPVDefaultBPictureCount, 0);
        set(CODECAPI_AVEncMPVGOPSize, 5 * fps);
        ComPtr<IMFMediaType> media;
        check_hresult(MFCreateMediaType(&media));
        check_hresult(media->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video));
        check_hresult(media->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_H264));
        check_hresult(media->SetUINT32(MF_MT_AVG_BITRATE, bitrate));
        check_hresult(media->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive));
        check_hresult(media->SetUINT32(MF_MT_MPEG2_PROFILE, high ? eAVEncH264VProfile_High : eAVEncH264VProfile_Base));
        media->SetUINT32(MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709);
        media->SetUINT32(MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235);
        media->SetUINT32(MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709);
        media->SetUINT32(MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709);
        check_hresult(MFSetAttributeSize(media.Get(), MF_MT_FRAME_SIZE, size.w, size.h));
        check_hresult(MFSetAttributeRatio(media.Get(), MF_MT_FRAME_RATE, fps, 1));
        check_hresult(MFSetAttributeRatio(media.Get(), MF_MT_PIXEL_ASPECT_RATIO, 1, 1));
        check_hresult(transform->SetOutputType(0, media.Get(), 0));
        check_hresult(media->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_NV12));
        media->DeleteItem(MF_MT_MPEG2_PROFILE);
        media->DeleteItem(MF_MT_AVG_BITRATE);
        check_hresult(transform->SetInputType(0, media.Get(), 0));
        // Passthrough requires decode order to match presentation order.
        VARIANT bFrames{};
        const bool reordered = SUCCEEDED(api->GetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &bFrames))
            && (bFrames.vt == VT_UI4 || bFrames.vt == VT_I4) && bFrames.ulVal != 0;
        VariantClear(&bFrames);
        if (reordered) throw winrt::hresult_error(MF_E_INVALIDMEDIATYPE);
        check_hresult(transform->ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0));
        check_hresult(transform->ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0));
        check_hresult(transform->GetOutputStreamInfo(0, &info));
        if (!(info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES))) {
            const auto capacity = std::max<DWORD>(info.cbSize, size.w * size.h * 2);
            check_hresult(MFCreateAlignedMemoryBuffer(capacity, info.cbAlignment, &outputStorage));
        }
        if (!notice || !notice->signal) throw winrt::hresult_error(E_OUTOFMEMORY);
        check_hresult(events->BeginGetEvent(notice.Get(), nullptr));
    }
    ~Encoder() {
        payload.release();
        transform->ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
        transform->ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
    }
    bool ready() const { return tokens && outstanding.size() < 3; }
    void submit(ID3D11Texture2D* pixels, LONGLONG time, bool idr) {
        ComPtr<IMFSample> sample;
        ComPtr<IMFMediaBuffer> buffer;
        check_hresult(MFCreateSample(&sample));
        check_hresult(MFCreateDXGISurfaceBuffer(__uuidof(ID3D11Texture2D), pixels, 0, FALSE, &buffer));
        ComPtr<IMF2DBuffer> plane;
        check_hresult(buffer.As(&plane));
        DWORD length;
        check_hresult(plane->GetContiguousLength(&length));
        check_hresult(buffer->SetCurrentLength(length));
        check_hresult(sample->AddBuffer(buffer.Get()));
        check_hresult(sample->SetSampleTime(time));
        check_hresult(sample->SetSampleDuration(10000000 / fps));
        if (idr) set(CODECAPI_AVEncVideoForceKeyFrame, 1);
        check_hresult(transform->ProcessInput(0, sample.Get(), 0));
        outstanding.push_back(time);
        --tokens;
    }

    bool read() {
        MFT_OUTPUT_DATA_BUFFER result{};
        ComPtr<IMFSample> sample;
        if (outputStorage) {
            check_hresult(MFCreateSample(&sample));
            check_hresult(outputStorage->SetCurrentLength(0));
            check_hresult(sample->AddBuffer(outputStorage.Get()));
            result.pSample = sample.Get();
        }
        DWORD status = 0;
        HRESULT hr = transform->ProcessOutput(0, 1, &result, &status);
        if (result.pEvents) result.pEvents->Release();
        if (!sample) sample.Attach(result.pSample);
        if (hr == MF_E_TRANSFORM_NEED_MORE_INPUT) return false;
        check_hresult(hr);
        if (!sample || outstanding.empty()) throw winrt::hresult_error(E_UNEXPECTED);
        check_hresult(sample->GetSampleTime(&timestamp));
        if (timestamp != outstanding.front()) throw winrt::hresult_error(MF_E_INVALID_TIMESTAMP);
        outstanding.pop_front();
        payload.acquire(sample.Get());
        const DWORD n = payload.size();
        key = false;
        bool sps = false, pps = false;
        for (size_t i = 2; i+1 < n; ++i) {
            if (payload[i] != 1 || payload[i-1] || payload[i-2]) continue;
            BYTE unit = payload[i+1] & 31;
            if (unit == 7) sps = true;
            if (unit == 8) pps = true;
            if (unit == 1) return true;
            if (unit == 5 && sps && pps) { key = true; return true; }
        }
        // Do not feed AVCC, missing headers or interleaved access units into WebRTC.
        throw winrt::hresult_error(MF_E_INVALID_STREAM_DATA);
    }
    bool poll() {
        payload.release();
        for (unsigned i = 0; i < 16; ++i) {
            ComPtr<IMFMediaEvent> event;
            if (WaitForSingleObject(notice->signal.get(), 0) != WAIT_OBJECT_0) break;
            ResetEvent(notice->signal.get());
            check_hresult(events->EndGetEvent(notice->result.Get(), &event));
            notice->result.Reset();
            check_hresult(events->BeginGetEvent(notice.Get(), nullptr));
            MediaEventType type;
            HRESULT result;
            check_hresult(event->GetType(&type));
            check_hresult(event->GetStatus(&result));
            check_hresult(result);
            if (type == METransformNeedInput) ++tokens;
            if (type == METransformHaveOutput && read()) return true;
            if (type == MEError) throw winrt::hresult_error(E_FAIL);
        }
        return false;
    }
};
} // namespace jubbio::screen
