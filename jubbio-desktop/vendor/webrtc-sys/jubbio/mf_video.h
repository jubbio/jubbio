#pragma once
#include <memory>
#include "api/video_codecs/video_encoder_factory.h"
#include "api/video_codecs/video_decoder_factory.h"

namespace livekit_ffi {
// Availability is a capability probe; each session still validates its exact size/rate.
bool mf_h264_encoder_available();
std::unique_ptr<webrtc::VideoEncoderFactory> new_mf_encoder_factory();
std::unique_ptr<webrtc::VideoDecoderFactory> new_mf_decoder_factory();
bool mf_video_lifecycle_for_test(bool force_software);
}
