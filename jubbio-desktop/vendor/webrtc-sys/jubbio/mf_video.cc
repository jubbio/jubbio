// Media Foundation transforms are owned by their codec session. The asynchronous
// hardware encoder runs on one joined worker; no COM callback captures the owner.
#include "jubbio/mf_video.h"
#include <windows.h>
#include <mfapi.h>
#include <mferror.h>
#include <mfidl.h>
#include <mftransform.h>
#include <codecapi.h>
#include <wmcodecdsp.h>
#include <wrl/client.h>
#include <d3d11.h>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdio>
#include <future>
#include <map>
#include <mutex>
#include <optional>
#include <thread>
#include "api/video/i420_buffer.h"
#include "api/video/encoded_image.h"
#include "api/environment/environment_factory.h"
#include "api/video_codecs/video_encoder_software_fallback_wrapper.h"
#include "api/video_codecs/video_encoder_factory_template.h"
#include "api/video_codecs/video_encoder_factory_template_open_h264_adapter.h"
#include "api/video_codecs/video_decoder.h"
#include "api/video/video_frame.h"
#include "common_video/h264/h264_common.h"
#include "modules/video_coding/include/video_error_codes.h"
#include "modules/video_coding/include/video_codec_interface.h"
#include "rtc_base/logging.h"
#include "third_party/libyuv/include/libyuv.h"

namespace livekit_ffi {
namespace {
using Microsoft::WRL::ComPtr;
using namespace webrtc;

struct ComScope {
  HRESULT com = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
  ~ComScope() { if (SUCCEEDED(com)) CoUninitialize(); }
  bool ok() const { return SUCCEEDED(com) || com == RPC_E_CHANGED_MODE; }
};
struct Runtime : ComScope {
  HRESULT mf = ComScope::ok() ? MFStartup(MF_VERSION, MFSTARTUP_LITE) : com;
  ~Runtime() { if (SUCCEEDED(mf)) MFShutdown(); }
  bool ok() const { return SUCCEEDED(mf); }
};

struct Activations {
  IMFActivate** items = nullptr;
  UINT32 count = 0;
  ~Activations() { for (UINT32 i = 0; i < count; ++i) items[i]->Release(); CoTaskMemFree(items); }
  bool enumerate() {
    MFT_REGISTER_TYPE_INFO input{MFMediaType_Video, MFVideoFormat_NV12};
    MFT_REGISTER_TYPE_INFO output{MFMediaType_Video, MFVideoFormat_H264};
    return SUCCEEDED(MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER, &input, &output, &items, &count));
  }
};

std::vector<SdpVideoFormat> Formats() {
  return {SdpVideoFormat("H264", {{"level-asymmetry-allowed", "1"}, {"packetization-mode", "1"}, {"profile-level-id", "42e01f"}})};
}

void SetCodecUInt(ICodecAPI* api, const GUID& key, ULONG value) {
  if (!api) return;
  VARIANT v; VariantInit(&v); v.vt = VT_UI4; v.ulVal = value;
  api->SetValue(&key, &v);
}

struct BufferLock {
  ComPtr<IMFMediaBuffer> buffer;
  BYTE* data = nullptr;
  DWORD length = 0;
  explicit BufferLock(IMFMediaBuffer* value) : buffer(value) {
    if (FAILED(buffer->Lock(&data, nullptr, &length))) data = nullptr;
  }
  ~BufferLock() { if (data) buffer->Unlock(); }
};

// MFT encoders normally produce Annex B. Accept length-prefixed output too.
bool AnnexB(const BYTE* data, size_t size, std::vector<uint8_t>& out) {
  if (size >= 4 && data[0] == 0 && data[1] == 0 && (data[2] == 1 || (data[2] == 0 && data[3] == 1))) {
    out.insert(out.end(), data, data + size); return true;
  }
  size_t at = 0;
  while (at + 4 <= size) {
    size_t n = (size_t(data[at]) << 24) | (size_t(data[at+1]) << 16) | (size_t(data[at+2]) << 8) | data[at+3];
    at += 4;
    if (n == 0 || n > size - at) return false;
    out.insert(out.end(), {0, 0, 0, 1}); out.insert(out.end(), data + at, data + at + n); at += n;
  }
  return at == size && !out.empty();
}

class MfEncoder final : public VideoEncoder {
 public:
  explicit MfEncoder(bool unavailable_for_test = false) : unavailable_for_test_(unavailable_for_test) {}
  explicit MfEncoder(std::unique_ptr<VideoEncoder> startup) : startup_(std::move(startup)) {}
  ~MfEncoder() override { Release(); }
  int InitEncode(const VideoCodec* codec, const Settings& settings) override {
    Release();
    if (unavailable_for_test_ || !codec || codec->width == 0 || codec->height == 0 || codec->width % 2 || codec->height % 2) return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
    codec_ = *codec;
    bitrate_.store(codec->startBitrate * 1000);
    stop_.store(false); failed_.store(false); key_.store(true);
    // WebRTC can construct a raw encoder briefly before the selector switches
    // to pre-encoded passthrough. Waiting for a throwaway hardware session to
    // open and join during that switch stalls audio on the shared RTC worker.
    // The wrapper only calls Encode here for real raw input.
    if (startup_ && startup_->InitEncode(codec, settings) == WEBRTC_VIDEO_CODEC_OK) {
      startup_->RegisterEncodeCompleteCallback(callback_);
      awaiting_input_ = true;
      return WEBRTC_VIDEO_CODEC_OK;
    }
    if (!StartWorker().get()) { Release(); return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE; }
    return WEBRTC_VIDEO_CODEC_OK;
  }
  int32_t RegisterEncodeCompleteCallback(EncodedImageCallback* callback) override {
    if (startup_) startup_->RegisterEncodeCompleteCallback(callback);
    std::lock_guard<std::mutex> lock(callback_mutex_); callback_ = callback; return WEBRTC_VIDEO_CODEC_OK;
  }
  int32_t Release() override {
    stop_.store(true); wake_.notify_all();
    if (worker_.joinable()) worker_.join();
    if (awaiting_input_) { awaiting_input_ = false; startup_->Release(); }
    if (starting_.valid()) { starting_.get(); startup_->Release(); }
    std::lock_guard<std::mutex> lock(mutex_); pending_.reset();
    return WEBRTC_VIDEO_CODEC_OK;
  }
  int32_t Encode(const VideoFrame& frame, const std::vector<VideoFrameType>* types) override {
    if (awaiting_input_) {
      starting_ = StartWorker();
      awaiting_input_ = false;
    }
    if (starting_.valid()) {
      if (starting_.wait_for(std::chrono::seconds(0)) != std::future_status::ready)
        return startup_->Encode(frame, types);
      const bool ready = starting_.get();
      startup_->Release();
      if (!ready) return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
      key_.store(true);
    }
    if (failed_.load() || !worker_.joinable()) return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
    if (types && !types->empty() && (*types)[0] == VideoFrameType::kVideoFrameKey) key_.store(true);
    if (bitrate_.load() == 0 || (types && !types->empty() && (*types)[0] == VideoFrameType::kEmptyFrame)) { ReportDrop(frame.rtp_timestamp()); return WEBRTC_VIDEO_CODEC_OK; }
    std::optional<uint32_t> dropped;
    { std::lock_guard<std::mutex> lock(mutex_); if (pending_) dropped = pending_->rtp_timestamp(); pending_ = frame; }
    if (dropped) ReportDrop(*dropped);
    wake_.notify_one();
    return WEBRTC_VIDEO_CODEC_OK;
  }
  void SetRates(const RateControlParameters& rates) override {
    if (awaiting_input_ || starting_.valid()) startup_->SetRates(rates);
    bitrate_.store(rates.bitrate.get_sum_bps());
    wake_.notify_one();
  }
#ifdef LIVEKIT_TEST
  bool HasWorkerForTest() const { return worker_.joinable(); }
#endif
  EncoderInfo GetEncoderInfo() const override {
    EncoderInfo info;
    info.implementation_name = "MediaFoundation H264 (hardware)";
    info.is_hardware_accelerated = true;
    info.supports_native_handle = false;
    info.supports_simulcast = false;
    info.scaling_settings = ScalingSettings::kOff;
    info.preferred_pixel_formats = {VideoFrameBuffer::Type::kI420};
    return info;
  }

 private:
  std::future<bool> StartWorker() {
    std::promise<bool> ready;
    auto result = ready.get_future();
    worker_ = std::thread([this, ready = std::move(ready)]() mutable { Run(std::move(ready)); });
    return result;
  }
  void ReportDrop(uint32_t timestamp) {
    std::lock_guard<std::mutex> lock(callback_mutex_);
    if (callback_) callback_->OnFrameDropped(timestamp, 0, true);
  }
  struct Meta { uint32_t rtp; int64_t ntp; int64_t capture; VideoRotation rotation; };
  bool Configure(IMFTransform* transform) {
    ComPtr<IMFAttributes> attributes;
    if (FAILED(transform->GetAttributes(&attributes)) || FAILED(attributes->SetUINT32(MF_TRANSFORM_ASYNC_UNLOCK, TRUE))) return false;
    attributes->SetUINT32(MF_LOW_LATENCY, TRUE);
    ComPtr<ICodecAPI> api; transform->QueryInterface(IID_PPV_ARGS(&api));
    if (api) {
      VARIANT low; VariantInit(&low); low.vt = VT_BOOL; low.boolVal = VARIANT_TRUE;
      api->SetValue(&CODECAPI_AVLowLatencyMode, &low);
      SetCodecUInt(api.Get(), CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_CBR);
      SetCodecUInt(api.Get(), CODECAPI_AVEncMPVDefaultBPictureCount, 0);
      SetCodecUInt(api.Get(), CODECAPI_AVEncMPVGOPSize, (std::max)(1u, codec_.maxFramerate * 2));
    }
    ComPtr<IMFMediaType> output, input;
    if (FAILED(MFCreateMediaType(&output)) || FAILED(MFCreateMediaType(&input))) return false;
    output->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
    output->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_H264);
    output->SetUINT32(MF_MT_AVG_BITRATE, (std::max)(64'000u, bitrate_.load()));
    output->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive);
    output->SetUINT32(MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base);
    MFSetAttributeSize(output.Get(), MF_MT_FRAME_SIZE, codec_.width, codec_.height);
    MFSetAttributeRatio(output.Get(), MF_MT_FRAME_RATE, (std::max)(1u, codec_.maxFramerate), 1);
    MFSetAttributeRatio(output.Get(), MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
    if (FAILED(transform->SetOutputType(0, output.Get(), 0))) return false;
    output->CopyAllItems(input.Get()); input->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_NV12);
    input->DeleteItem(MF_MT_MPEG2_PROFILE); input->DeleteItem(MF_MT_AVG_BITRATE);
    input->SetUINT32(MF_MT_DEFAULT_STRIDE, codec_.width);
    if (FAILED(transform->SetInputType(0, input.Get(), 0))) return false;
    return SUCCEEDED(transform->ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)) && SUCCEEDED(transform->ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0));
  }

  bool Output(IMFTransform* transform, std::map<LONGLONG, Meta>& in_flight) {
    MFT_OUTPUT_STREAM_INFO info{};
    if (FAILED(transform->GetOutputStreamInfo(0, &info))) return false;
    ComPtr<IMFSample> sample;
    ComPtr<IMFMediaBuffer> buffer;
    if (!(info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES))) {
      if (FAILED(MFCreateSample(&sample)) || FAILED(MFCreateMemoryBuffer((std::max)(info.cbSize, DWORD(codec_.width) * codec_.height * 2), &buffer)) || FAILED(sample->AddBuffer(buffer.Get()))) return false;
    }
    MFT_OUTPUT_DATA_BUFFER output{}; output.pSample = sample.Get();
    DWORD status = 0;
    HRESULT hr = transform->ProcessOutput(0, 1, &output, &status);
    if (output.pEvents) output.pEvents->Release();
    if (!sample && output.pSample) sample.Attach(output.pSample);
    if (hr == MF_E_TRANSFORM_NEED_MORE_INPUT) return true;
    if (FAILED(hr) || !sample) return false;
    LONGLONG time = 0;
    if (FAILED(sample->GetSampleTime(&time))) return false;
    auto meta = in_flight.find(time);
    if (meta == in_flight.end()) return false;
    if (FAILED(sample->ConvertToContiguousBuffer(&buffer))) return false;
    BufferLock pixels(buffer.Get()); if (!pixels.data) return false;
    std::vector<uint8_t> packet;
    if (!AnnexB(pixels.data, pixels.length, packet)) return false;
    bool keyframe = false, has_sps = false;
    for (const auto& nal : H264::FindNaluIndices(packet)) {
      auto type = H264::ParseNaluType(packet[nal.payload_start_offset]);
      keyframe |= type == H264::kIdr; has_sps |= type == H264::kSps;
    }
    if (keyframe && !has_sps) {
      ComPtr<IMFMediaType> type; UINT32 size = 0;
      if (SUCCEEDED(transform->GetOutputCurrentType(0, &type)) && SUCCEEDED(type->GetBlobSize(MF_MT_MPEG_SEQUENCE_HEADER, &size)) && size <= 64 * 1024) {
        std::vector<uint8_t> header(size), prefix;
        if (SUCCEEDED(type->GetBlob(MF_MT_MPEG_SEQUENCE_HEADER, header.data(), size, nullptr)) && AnnexB(header.data(), header.size(), prefix)) { prefix.insert(prefix.end(), packet.begin(), packet.end()); packet.swap(prefix); }
      }
    }
    EncodedImage image;
    image.SetEncodedData(EncodedImageBuffer::Create(packet.data(), packet.size()));
    image._encodedWidth = codec_.width; image._encodedHeight = codec_.height;
    image.SetRtpTimestamp(meta->second.rtp); image.ntp_time_ms_ = meta->second.ntp;
    image.capture_time_ms_ = meta->second.capture; image.rotation_ = meta->second.rotation;
    image._frameType = keyframe ? VideoFrameType::kVideoFrameKey : VideoFrameType::kVideoFrameDelta;
    image.SetSimulcastIndex(0); image.timing_.flags = VideoSendTiming::kInvalid;
    CodecSpecificInfo codec_info{}; codec_info.codecType = kVideoCodecH264;
    codec_info.codecSpecific.H264.idr_frame = keyframe;
    codec_info.codecSpecific.H264.packetization_mode = H264PacketizationMode::NonInterleaved;
    in_flight.erase(meta);
    std::lock_guard<std::mutex> lock(callback_mutex_);
    if (callback_) callback_->OnEncodedImage(image, &codec_info);
    return true;
  }

  void Run(std::promise<bool> ready) {
    Runtime runtime;
    ComPtr<IMFTransform> transform;
    ComPtr<IMFActivate> activation;
    ComPtr<IMFMediaEventGenerator> events;
    Activations candidates;
    if (runtime.ok() && candidates.enumerate()) {
      for (UINT32 i = 0; i < candidates.count && !stop_.load(); ++i) {
        if (SUCCEEDED(candidates.items[i]->ActivateObject(IID_PPV_ARGS(&transform))) && Configure(transform.Get()) && SUCCEEDED(transform.As(&events))) { activation = candidates.items[i]; break; }
        events.Reset(); transform.Reset(); candidates.items[i]->ShutdownObject();
      }
    }
    ready.set_value(bool(activation));
    if (!activation) return;
    RTC_LOG(LS_INFO) << "Jubbio: Media Foundation hardware encoder started " << codec_.width << "x" << codec_.height << " @ " << codec_.maxFramerate;
    ComPtr<ICodecAPI> api; transform.As(&api);
    std::map<LONGLONG, Meta> in_flight;
    unsigned tokens = 0, last_bitrate = 0;
    LONGLONG sequence = 0;
    bool good = true;
    auto last_progress = std::chrono::steady_clock::now();
    while (good && !stop_.load()) {
      for (int i = 0; i < 32; ++i) {
        ComPtr<IMFMediaEvent> event;
        HRESULT hr = events->GetEvent(MF_EVENT_FLAG_NO_WAIT, &event);
        if (hr == MF_E_NO_EVENTS_AVAILABLE) break;
        if (FAILED(hr)) { good = false; break; }
        HRESULT event_status = S_OK; event->GetStatus(&event_status);
        MediaEventType type = MEUnknown; event->GetType(&type);
        if (FAILED(event_status) || type == MEError) { good = false; break; }
        if (type == METransformNeedInput) tokens = (std::min)(tokens + 1, 4u);
        if (type == METransformHaveOutput) {
          if (!Output(transform.Get(), in_flight)) { good = false; break; }
          last_progress = std::chrono::steady_clock::now();
        }
      }
      std::optional<VideoFrame> frame;
      if (tokens && in_flight.size() < 4) { std::lock_guard<std::mutex> lock(mutex_); frame.swap(pending_); }
      if (frame) {
        auto yuv = frame->video_frame_buffer()->ToI420();
        if (!yuv || yuv->width() != codec_.width || yuv->height() != codec_.height) { good = false; break; }
        unsigned bps = bitrate_.load();
        if (bps != last_bitrate) { SetCodecUInt(api.Get(), CODECAPI_AVEncCommonMeanBitRate, bps); last_bitrate = bps; }
        // A subscriber can miss the initial IDR while switching resolution.
        // Provide a second independent frame shortly after each encoder initialization.
        if (key_.exchange(false) || sequence == 2)
          SetCodecUInt(api.Get(), CODECAPI_AVEncVideoForceKeyFrame, 1);
        ComPtr<IMFSample> sample; ComPtr<IMFMediaBuffer> buffer;
        DWORD size = DWORD(codec_.width) * codec_.height * 3 / 2;
        if (FAILED(MFCreateSample(&sample)) || FAILED(MFCreateMemoryBuffer(size, &buffer))) { good = false; break; }
        {
          BufferLock pixels(buffer.Get()); if (!pixels.data) { good = false; break; }
          if (libyuv::I420ToNV12(yuv->DataY(), yuv->StrideY(), yuv->DataU(), yuv->StrideU(), yuv->DataV(), yuv->StrideV(), pixels.data, codec_.width, pixels.data + DWORD(codec_.width) * codec_.height, codec_.width, codec_.width, codec_.height) != 0) { good = false; break; }
        }
        buffer->SetCurrentLength(size); sample->AddBuffer(buffer.Get());
        LONGLONG time = ++sequence * 10'000'000 / (std::max)(1u, codec_.maxFramerate);
        sample->SetSampleTime(time); sample->SetSampleDuration(10'000'000 / (std::max)(1u, codec_.maxFramerate));
        if (FAILED(transform->ProcessInput(0, sample.Get(), 0))) { good = false; break; }
        if (in_flight.empty()) last_progress = std::chrono::steady_clock::now();
        in_flight.emplace(time, Meta{frame->rtp_timestamp(), frame->ntp_time_ms(), frame->render_time_ms(), frame->rotation()});
        --tokens;
      }
      // Broken drivers must cause a software fallback, never a permanently frozen stream.
      std::unique_lock<std::mutex> lock(mutex_);
      if ((!in_flight.empty() || pending_) && std::chrono::steady_clock::now() - last_progress > std::chrono::seconds(2)) { good = false; break; }
      if (stop_.load()) break;
      wake_.wait_for(lock, std::chrono::milliseconds(in_flight.empty() && !pending_ ? 100 : 2));
    }
    failed_.store(!good);
    transform->ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
    transform->ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
    events.Reset(); api.Reset(); transform.Reset(); activation->ShutdownObject();
  }
  VideoCodec codec_{};
  std::atomic<bool> stop_{true}, failed_{false}, key_{true};
  std::atomic<unsigned> bitrate_{0};
  std::thread worker_;
  std::mutex mutex_, callback_mutex_;
  std::condition_variable wake_;
  std::optional<VideoFrame> pending_;
  EncodedImageCallback* callback_ = nullptr; // WebRTC owns this; Release joins before unregister/destruction.
  std::unique_ptr<VideoEncoder> startup_;
  std::future<bool> starting_;
  bool awaiting_input_ = false;
  bool unavailable_for_test_ = false;
};

class MfEncoderFactory final : public VideoEncoderFactory {
 public:
  std::vector<SdpVideoFormat> GetSupportedFormats() const override { return Formats(); }
  std::unique_ptr<VideoEncoder> Create(const Environment& env, const SdpVideoFormat& format) override {
    if (format.name != "H264") return nullptr;
    using SoftwareFactory = VideoEncoderFactoryTemplate<OpenH264EncoderTemplateAdapter>;
    auto software = SoftwareFactory().Create(env, format);
    if (!software) return nullptr;
    return CreateVideoEncoderSoftwareFallbackWrapper(env, std::move(software), std::make_unique<MfEncoder>(SoftwareFactory().Create(env, format)), false);
  }
};

// The system H264 decoder supplies the decoder missing from some Windows
// libwebrtc prebuilts. D3D11/DXVA is enabled when the device supports video;
// NV12 system-memory output remains the fallback on machines without a GPU.
class MfDecoder final : public VideoDecoder {
 public:
  explicit MfDecoder(bool allow_hardware = true) : allow_hardware_(allow_hardware) {}
  ~MfDecoder() override { Release(); }
  bool Configure(const Settings&) override {
    std::lock_guard<std::mutex> lock(mutex_);
    ComScope call;
    Reset();
    if (!call.ok() || FAILED(MFStartup(MF_VERSION, MFSTARTUP_LITE))) return false;
    started_ = true;
    if (FAILED(CoCreateInstance(CLSID_CMSH264DecoderMFT, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&transform_)))) { Reset(); return false; }
    ComPtr<IMFAttributes> attributes;
    if (SUCCEEDED(transform_->GetAttributes(&attributes))) {
      attributes->SetUINT32(MF_LOW_LATENCY, TRUE);
      UINT32 aware = 0;
      if (allow_hardware_ && SUCCEEDED(attributes->GetUINT32(MF_SA_D3D11_AWARE, &aware)) && aware) {
        D3D_FEATURE_LEVEL level;
        UINT token = 0;
        if (SUCCEEDED(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION, &device_, &level, &context_)) && SUCCEEDED(MFCreateDXGIDeviceManager(&token, &manager_)) && SUCCEEDED(manager_->ResetDevice(device_.Get(), token))) {
          ComPtr<ID3D10Multithread> multithread;
          if (SUCCEEDED(context_.As(&multithread))) multithread->SetMultithreadProtected(TRUE);
          hardware_ = SUCCEEDED(transform_->ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, reinterpret_cast<ULONG_PTR>(manager_.Get())));
        }
      }
    }
    ComPtr<IMFMediaType> input;
    if (FAILED(MFCreateMediaType(&input))) { Reset(); return false; }
    input->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video); input->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_H264);
    if (FAILED(transform_->SetInputType(0, input.Get(), 0))) { Reset(); return false; }
    transform_->ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
    transform_->ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);
    return true;
  }
  int32_t RegisterDecodeCompleteCallback(DecodedImageCallback* callback) override {
    std::lock_guard<std::mutex> lock(mutex_); callback_ = callback; return WEBRTC_VIDEO_CODEC_OK;
  }
  int32_t Release() override {
    std::lock_guard<std::mutex> lock(mutex_);
    ComScope call; Reset(); return WEBRTC_VIDEO_CODEC_OK;
  }
  int32_t Decode(const EncodedImage& image, bool, int64_t render_time_ms) override {
    std::lock_guard<std::mutex> lock(mutex_);
    ComScope call;
    if (!call.ok() || !transform_ || !callback_ || image.size() == 0 || image.size() > 64 * 1024 * 1024) return WEBRTC_VIDEO_CODEC_UNINITIALIZED;
    ComPtr<IMFSample> sample; ComPtr<IMFMediaBuffer> buffer;
    if (FAILED(MFCreateSample(&sample)) || FAILED(MFCreateMemoryBuffer(static_cast<DWORD>(image.size()), &buffer))) return WEBRTC_VIDEO_CODEC_ERROR;
    { BufferLock data(buffer.Get()); if (!data.data) return WEBRTC_VIDEO_CODEC_ERROR; memcpy(data.data, image.data(), image.size()); }
    buffer->SetCurrentLength(static_cast<DWORD>(image.size())); sample->AddBuffer(buffer.Get());
    auto time = ++sequence_ * 333333;
    sample->SetSampleTime(time); sample->SetSampleDuration(333333);
    if (image._frameType == VideoFrameType::kVideoFrameKey) sample->SetUINT32(MFSampleExtension_CleanPoint, TRUE);
    auto hr = transform_->ProcessInput(0, sample.Get(), 0);
    if (hr == MF_E_NOTACCEPTING) { if (!Drain()) return WEBRTC_VIDEO_CODEC_ERROR; hr = transform_->ProcessInput(0, sample.Get(), 0); }
    if (FAILED(hr)) { fprintf(stderr, "MF decoder ProcessInput failed: 0x%08lx\n", static_cast<unsigned long>(hr)); return WEBRTC_VIDEO_CODEC_ERROR; }
    frames_.emplace(time, std::make_pair(image.RtpTimestamp(), render_time_ms));
    if (frames_.size() > 16) { frames_.clear(); transform_->ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0); return WEBRTC_VIDEO_CODEC_ERROR; }
    return Drain() ? WEBRTC_VIDEO_CODEC_OK : WEBRTC_VIDEO_CODEC_ERROR;
  }
  DecoderInfo GetDecoderInfo() const override {
    std::lock_guard<std::mutex> lock(mutex_);
    DecoderInfo info; info.implementation_name = hardware_ ? "MediaFoundation H264 (D3D11)" : "MediaFoundation H264 (system)";
    info.is_hardware_accelerated = hardware_; return info;
  }
 private:
  void Reset() {
    if (transform_) { transform_->ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0); transform_->ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0); }
    transform_.Reset(); staging_.Reset(); manager_.Reset(); context_.Reset(); device_.Reset();
    frames_.clear(); sequence_ = 0; width_ = height_ = coded_height_ = offset_x_ = offset_y_ = 0; hardware_ = false;
    if (started_) MFShutdown(); started_ = false;
  }
  bool Negotiate() {
    for (DWORD i = 0; i < 64; ++i) {
      ComPtr<IMFMediaType> type; GUID subtype{};
      if (FAILED(transform_->GetOutputAvailableType(0, i, &type))) return false;
      if (FAILED(type->GetGUID(MF_MT_SUBTYPE, &subtype)) || subtype != MFVideoFormat_NV12) continue;
      if (FAILED(transform_->SetOutputType(0, type.Get(), 0))) continue;
      UINT32 width = 0, height = 0;
      if (FAILED(MFGetAttributeSize(type.Get(), MF_MT_FRAME_SIZE, &width, &height)) || width == 0 || height == 0 || width > 7680 || height > 4320) return false;
      width_ = width; height_ = coded_height_ = height; offset_x_ = offset_y_ = 0;
      MFVideoArea area{}; UINT32 size = 0;
      if (SUCCEEDED(type->GetBlob(MF_MT_MINIMUM_DISPLAY_APERTURE, reinterpret_cast<BYTE*>(&area), sizeof(area), &size)) && size == sizeof(area) && area.OffsetX.value >= 0 && area.OffsetY.value >= 0 && area.Area.cx > 0 && area.Area.cy > 0 && UINT32(area.OffsetX.value + area.Area.cx) <= width && UINT32(area.OffsetY.value + area.Area.cy) <= height) {
        offset_x_ = area.OffsetX.value; offset_y_ = area.OffsetY.value; width_ = area.Area.cx; height_ = area.Area.cy;
      }
      stride_ = static_cast<LONG>(width);
      UINT32 stride = 0; if (SUCCEEDED(type->GetUINT32(MF_MT_DEFAULT_STRIDE, &stride))) stride_ = static_cast<LONG>(stride);
      staging_.Reset();
      return stride_ > 0 && UINT32(stride_) >= width_ && offset_x_ % 2 == 0 && offset_y_ % 2 == 0;
    }
    return false;
  }
  bool Deliver(const BYTE* pixels, UINT stride, UINT coded_height, LONGLONG time) {
    auto found = frames_.find(time); if (found == frames_.end()) return false;
    auto yuv = I420Buffer::Create(width_, height_);
    auto y = pixels + offset_y_ * stride + offset_x_;
    auto uv = pixels + coded_height * stride + offset_y_ / 2 * stride + offset_x_;
    if (libyuv::NV12ToI420(y, stride, uv, stride, yuv->MutableDataY(), yuv->StrideY(), yuv->MutableDataU(), yuv->StrideU(), yuv->MutableDataV(), yuv->StrideV(), width_, height_) != 0) return false;
    auto frame = VideoFrame::Builder().set_video_frame_buffer(yuv).set_rtp_timestamp(found->second.first).set_timestamp_ms(found->second.second).build();
    frames_.erase(found);
    callback_->Decoded(frame);
    return true;
  }
  bool Drain() {
    for (int tries = 0; tries < 32; ++tries) {
      MFT_OUTPUT_STREAM_INFO info{};
      if (FAILED(transform_->GetOutputStreamInfo(0, &info))) return false;
      ComPtr<IMFSample> sample; ComPtr<IMFMediaBuffer> buffer;
      if (!(info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES))) {
        if (FAILED(MFCreateSample(&sample)) || FAILED(MFCreateMemoryBuffer((std::max)(info.cbSize, DWORD(stride_) * coded_height_ * 3 / 2), &buffer)) || FAILED(sample->AddBuffer(buffer.Get()))) return false;
      }
      MFT_OUTPUT_DATA_BUFFER output{}; output.pSample = sample.Get(); DWORD status = 0;
      auto hr = transform_->ProcessOutput(0, 1, &output, &status);
      if (output.pEvents) output.pEvents->Release();
      if (!sample && output.pSample) sample.Attach(output.pSample);
      if (hr == MF_E_TRANSFORM_NEED_MORE_INPUT) return true;
      if (hr == MF_E_TRANSFORM_STREAM_CHANGE || hr == MF_E_TRANSFORM_TYPE_NOT_SET) { if (!Negotiate()) return false; continue; }
      if (FAILED(hr) || !sample) { fprintf(stderr, "MF decoder ProcessOutput failed: 0x%08lx\n", static_cast<unsigned long>(hr)); return false; }
      LONGLONG time = 0; if (FAILED(sample->GetSampleTime(&time))) return false;
      if (FAILED(sample->GetBufferByIndex(0, &buffer))) return false;
      ComPtr<IMFDXGIBuffer> dxgi;
      if (hardware_ && SUCCEEDED(buffer.As(&dxgi))) {
        ComPtr<ID3D11Texture2D> texture; UINT subresource = 0;
        if (FAILED(dxgi->GetResource(IID_PPV_ARGS(&texture))) || FAILED(dxgi->GetSubresourceIndex(&subresource))) return false;
        D3D11_TEXTURE2D_DESC desc{}; texture->GetDesc(&desc);
        if (desc.Format != DXGI_FORMAT_NV12 || desc.Width < offset_x_ + width_ || desc.Height < offset_y_ + height_) return false;
        if (!staging_) {
          desc.Usage = D3D11_USAGE_STAGING; desc.BindFlags = 0; desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ; desc.MiscFlags = 0; desc.ArraySize = 1; desc.MipLevels = 1;
          if (FAILED(device_->CreateTexture2D(&desc, nullptr, &staging_))) return false;
        }
        context_->CopySubresourceRegion(staging_.Get(), 0, 0, 0, 0, texture.Get(), subresource, nullptr);
        D3D11_MAPPED_SUBRESOURCE data{};
        if (FAILED(context_->Map(staging_.Get(), 0, D3D11_MAP_READ, 0, &data))) return false;
        bool delivered = Deliver(static_cast<const BYTE*>(data.pData), data.RowPitch, desc.Height, time);
        context_->Unmap(staging_.Get(), 0);
        if (!delivered) return false;
      } else {
        if (FAILED(sample->ConvertToContiguousBuffer(&buffer))) return false;
        BufferLock pixels(buffer.Get());
        if (!pixels.data || pixels.length < size_t(stride_) * coded_height_ * 3 / 2 || !Deliver(pixels.data, stride_, coded_height_, time)) return false;
      }
    }
    return false;
  }
  mutable std::mutex mutex_;
  bool started_ = false, hardware_ = false;
  ComPtr<IMFTransform> transform_;
  ComPtr<ID3D11Device> device_;
  ComPtr<ID3D11DeviceContext> context_;
  ComPtr<IMFDXGIDeviceManager> manager_;
  ComPtr<ID3D11Texture2D> staging_;
  UINT32 width_ = 0, height_ = 0, coded_height_ = 0, offset_x_ = 0, offset_y_ = 0;
  LONG stride_ = 0;
  LONGLONG sequence_ = 0;
  std::map<LONGLONG, std::pair<uint32_t, int64_t>> frames_;
  DecodedImageCallback* callback_ = nullptr;
  bool allow_hardware_ = true;
};

class MfDecoderFactory final : public VideoDecoderFactory {
 public:
  std::vector<SdpVideoFormat> GetSupportedFormats() const override {
    static const bool available = [] { MfDecoder decoder(false); VideoDecoder::Settings settings; settings.set_codec_type(kVideoCodecH264); return decoder.Configure(settings); }();
    if (!available) return {};
    auto formats = Formats();
    // The Windows decoder accepts Baseline/Main/High streams from browsers.
    for (const char* profile : {"42001f", "4d001f", "640c1f", "64001f"}) {
      auto format = formats.front(); format.parameters["profile-level-id"] = profile; formats.push_back(std::move(format));
    }
    auto packetized = formats;
    for (auto format : packetized) { format.parameters["packetization-mode"] = "0"; formats.push_back(std::move(format)); }
    return formats;
  }
  std::unique_ptr<VideoDecoder> Create(const Environment&, const SdpVideoFormat& format) override { return format.name == "H264" ? std::make_unique<MfDecoder>() : nullptr; }
};
} // namespace

bool mf_h264_encoder_available() {
  static const bool available = [] { Runtime runtime; Activations candidates; return runtime.ok() && candidates.enumerate() && candidates.count > 0; }();
  return available;
}
std::unique_ptr<webrtc::VideoEncoderFactory> new_mf_encoder_factory() { return std::make_unique<MfEncoderFactory>(); }
std::unique_ptr<webrtc::VideoDecoderFactory> new_mf_decoder_factory() { return std::make_unique<MfDecoderFactory>(); }

#ifdef LIVEKIT_TEST
bool mf_video_lifecycle_for_test(bool force_software) {
  using namespace webrtc;
  struct Encoded final : EncodedImageCallback {
    std::mutex mutex;
    std::condition_variable ready;
    std::vector<EncodedImage> frames;
    Result OnEncodedImage(const EncodedImage& image, const CodecSpecificInfo*) override {
      std::lock_guard<std::mutex> lock(mutex); frames.push_back(image); ready.notify_all(); return Result(Result::OK);
    }
    void OnFrameDropped(uint32_t, int, bool) override {}
  };
  struct DecodedSink final : DecodedImageCallback {
    int count = 0;
    bool valid = true;
    int32_t Decoded(VideoFrame& frame) override {
      auto yuv = frame.video_frame_buffer()->ToI420();
      valid &= yuv && yuv->width() == 128 && yuv->height() == 96 && std::abs(int(yuv->DataY()[0]) - 81) < 12;
      ++count; return 0;
    }
  };
  const auto env = CreateEnvironment();
  using SoftwareFactory = VideoEncoderFactoryTemplate<OpenH264EncoderTemplateAdapter>;
  for (int session = 0; session < 6; ++session) {
    Encoded encoded;
    auto native = force_software ? std::make_unique<MfEncoder>(true)
                                 : std::make_unique<MfEncoder>(SoftwareFactory().Create(env, Formats().front()));
    auto* observed = native.get();  // Owned by the fallback wrapper below.
    auto encoder = CreateVideoEncoderSoftwareFallbackWrapper(env, SoftwareFactory().Create(env, Formats().front()), std::move(native), false);
    VideoCodec codec{};
    codec.codecType = kVideoCodecH264; codec.width = 128; codec.height = 96;
    codec.maxFramerate = 30; codec.startBitrate = 300; codec.maxBitrate = 1000; codec.minBitrate = 64;
    VideoEncoder::Settings settings(VideoEncoder::Capabilities(false), 2, 1200);
    encoder->RegisterEncodeCompleteCallback(&encoded);
    if (encoder->InitEncode(&codec, settings) != WEBRTC_VIDEO_CODEC_OK) return false;
    if (!force_software && observed->HasWorkerForTest()) return false;
    // Also exercise cancellation after initialization, before the first input.
    if (session % 3 == 0) {
      encoder->Release();
      if (!force_software && observed->HasWorkerForTest()) return false;
      encoder->RegisterEncodeCompleteCallback(nullptr);
      continue;
    }
    auto pixels = I420Buffer::Create(128, 96);
    memset(pixels->MutableDataY(), 81, pixels->StrideY() * 96);
    memset(pixels->MutableDataU(), 90, pixels->StrideU() * 48);
    memset(pixels->MutableDataV(), 240, pixels->StrideV() * 48);
    for (int i = 0; i < 6; ++i) {
      auto frame = VideoFrame::Builder().set_video_frame_buffer(pixels).set_rtp_timestamp(9000 + i * 3000).set_timestamp_us(100000 + i * 33333).build();
      std::vector<VideoFrameType> types{ i == 0 ? VideoFrameType::kVideoFrameKey : VideoFrameType::kVideoFrameDelta };
      if (encoder->Encode(frame, &types) != WEBRTC_VIDEO_CODEC_OK) return false;
      std::unique_lock<std::mutex> lock(encoded.mutex);
      if (!encoded.ready.wait_for(lock, std::chrono::seconds(3), [&] { return encoded.frames.size() > size_t(i); })) return false;
    }
    encoder->Release(); encoder->RegisterEncodeCompleteCallback(nullptr);
    if (!force_software && observed->HasWorkerForTest()) return false;
    DecodedSink decoded;
    MfDecoder decoder(!force_software);
    VideoDecoder::Settings decode_settings; decode_settings.set_codec_type(kVideoCodecH264);
    decoder.RegisterDecodeCompleteCallback(&decoded);
    if (!decoder.Configure(decode_settings)) { fprintf(stderr, "MF test: Configure failed\n"); return false; }
    for (const auto& frame : encoded.frames) if (decoder.Decode(frame, false, 0) != WEBRTC_VIDEO_CODEC_OK) { fprintf(stderr, "MF test: Decode failed\n"); return false; }
    if (decoded.count == 0 || !decoded.valid) { fprintf(stderr, "MF test: invalid decoded frames count=%d valid=%d\n", decoded.count, decoded.valid); return false; }
    decoder.Release(); decoder.RegisterDecodeCompleteCallback(nullptr);
    // Failure and partial-init teardown must also be repeatable.
    MfEncoder invalid;
    VideoCodec bad{};
    if (invalid.InitEncode(&bad, settings) != WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE) return false;
    invalid.Release();
  }
  return true;
}
#endif
} // namespace livekit_ffi
