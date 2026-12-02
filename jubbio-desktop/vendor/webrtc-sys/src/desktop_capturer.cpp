/*
 * Copyright 2025 LiveKit, Inc.
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

#include "livekit/desktop_capturer.h"

#include "modules/desktop_capture/desktop_capture_options.h"
#include "modules/desktop_capture/desktop_and_cursor_composer.h"
#include <cstring>

using SourceList = webrtc::DesktopCapturer::SourceList;

namespace livekit_ffi {
namespace {
template <typename ComposerFactory>
std::unique_ptr<webrtc::DesktopCapturer> with_cursor_composition(
    std::unique_ptr<webrtc::DesktopCapturer> capturer,
    bool include_cursor, ComposerFactory make_composer) {
  if (!capturer || !include_cursor) return capturer;
  return make_composer(std::move(capturer));
}
}  // namespace

std::unique_ptr<DesktopCapturer> new_desktop_capturer(
    DesktopCapturerOptions options) {
  webrtc::DesktopCaptureOptions webrtc_options =
      webrtc::DesktopCaptureOptions::CreateDefault();
#if defined(WEBRTC_MAC) && !defined(WEBRTC_IOS)
  webrtc_options.set_allow_sck_capturer(true);
  webrtc_options.set_allow_sck_system_picker(options.allow_sck_system_picker);
#endif /* defined(WEBRTC_MAC) && !defined(WEBRTC_IOS) */
#ifdef _WIN64
  switch (options.source_type) {
    case SourceType::Screen:
      webrtc_options.set_allow_wgc_screen_capturer(true);
      break;
    case SourceType::Window:
      webrtc_options.set_allow_wgc_window_capturer(true);
      // https://github.com/webrtc-sdk/webrtc/blob/m137_release/modules/desktop_capture/desktop_capture_options.h#L133-L142
      webrtc_options.set_enumerate_current_process_windows(false);
      break;
    default:
      break;
  }
  webrtc_options.set_allow_directx_capturer(true);
#endif /* _WIN64 */
#ifdef WEBRTC_USE_PIPEWIRE
  webrtc_options.set_allow_pipewire(true);
#endif /* WEBRTC_USE_PIPEWIRE */

  // This is a preference, not a guarantee: DXGI/GDI and other backends can
  // return cursor-free pixels. The composer below supplies that missing cursor.
  webrtc_options.set_prefer_cursor_embedded(options.include_cursor);

  std::unique_ptr<webrtc::DesktopCapturer> capturer = nullptr;
  switch (options.source_type) {
    case SourceType::Window:
      capturer = webrtc::DesktopCapturer::CreateWindowCapturer(webrtc_options);
      break;
    case SourceType::Screen:
      capturer = webrtc::DesktopCapturer::CreateScreenCapturer(webrtc_options);
      break;
    case SourceType::Generic:
      capturer = webrtc::DesktopCapturer::CreateGenericCapturer(webrtc_options);
      break;
    default:
      return nullptr;
  }

  if (!capturer) {
    return nullptr;
  }
  capturer = with_cursor_composition(
      std::move(capturer), options.include_cursor,
      [&webrtc_options](std::unique_ptr<webrtc::DesktopCapturer> raw) {
        return std::make_unique<webrtc::DesktopAndCursorComposer>(
            std::move(raw), webrtc_options);
      });
  return std::make_unique<DesktopCapturer>(std::move(capturer));
}

void DesktopCapturer::start(
    rust::Box<DesktopCapturerCallbackWrapper> callback) {
  this->callback = std::move(callback);
  capturer->Start(this);
}

void DesktopCapturer::OnCaptureResult(
    webrtc::DesktopCapturer::Result result,
    std::unique_ptr<webrtc::DesktopFrame> frame) {
  CaptureResult ret_result = CaptureResult::ErrorPermanent;
  switch (result) {
    case webrtc::DesktopCapturer::Result::SUCCESS:
      ret_result = CaptureResult::Success;
      break;
    case webrtc::DesktopCapturer::Result::ERROR_PERMANENT:
      ret_result = CaptureResult::ErrorPermanent;
      break;
    case webrtc::DesktopCapturer::Result::ERROR_TEMPORARY:
      ret_result = CaptureResult::ErrorTemporary;
      break;
    default:
      break;
  }
  if (callback) {
    (*callback)->on_capture_result(
        ret_result, std::make_unique<DesktopFrame>(std::move(frame)));
  }
}

rust::Vec<Source> DesktopCapturer::get_source_list() const {
  SourceList list{};
  bool res = capturer->GetSourceList(&list);
  rust::Vec<Source> source_list{};
  if (res) {
    for (auto& source : list) {
      source_list.push_back(Source{static_cast<uint64_t>(source.id),
                                   source.title, source.display_id});
    }
  }
  return source_list;
}

#ifdef LIVEKIT_TEST
namespace {
struct CursorTestState {
  int frames = 0;
  int destroyed = 0;
  bool embedded = false;
  bool occluded = false;
  webrtc::DesktopCapturer::Result result = webrtc::DesktopCapturer::Result::SUCCESS;
};
class CursorTestFrame final : public webrtc::BasicDesktopFrame {
 public:
  CursorTestFrame(webrtc::DesktopSize size, std::shared_ptr<CursorTestState> state)
      : BasicDesktopFrame(size), state_(std::move(state)) { ++state_->frames; }
  ~CursorTestFrame() override { --state_->frames; }
 private:
  std::shared_ptr<CursorTestState> state_;
};
class CursorTestCapturer final : public webrtc::DesktopCapturer {
 public:
  explicit CursorTestCapturer(std::shared_ptr<CursorTestState> state) : state_(std::move(state)) {}
  ~CursorTestCapturer() override { ++state_->destroyed; }
  void Start(Callback* callback) override { callback_ = callback; }
  bool SelectSource(SourceId id) override { return id == 1; }
  bool IsOccluded(const webrtc::DesktopVector&) override { return state_->occluded; }
  void CaptureFrame() override {
    if (state_->result != Result::SUCCESS) { callback_->OnCaptureResult(state_->result, nullptr); return; }
    auto frame = std::make_unique<CursorTestFrame>(webrtc::DesktopSize(8, 8), state_);
    std::memset(frame->data(), 0, frame->stride() * 8);
    frame->set_top_left(webrtc::DesktopVector(16, 32));
    frame->set_may_contain_cursor(state_->embedded);
    callback_->OnCaptureResult(Result::SUCCESS, std::move(frame));
  }
 private:
  std::shared_ptr<CursorTestState> state_;
  Callback* callback_ = nullptr; // Borrowed by the uniquely owning composer; never owns it back.
};
class CursorTestReceiver final : public webrtc::DesktopCapturer::Callback {
 public:
  int pixel = -1;
  webrtc::DesktopCapturer::Result result = webrtc::DesktopCapturer::Result::ERROR_PERMANENT;
  void OnCaptureResult(webrtc::DesktopCapturer::Result value,
                       std::unique_ptr<webrtc::DesktopFrame> frame) override {
    result = value;
    pixel = frame ? frame->data()[frame->stride() + 4] : -1; // (1,1), BGRA blue channel.
  }
};
}  // namespace

bool cursor_composition_regression_for_test() {
  using Result = webrtc::DesktopCapturer::Result;
  for (int cycle = 0; cycle < 12; ++cycle) {
    for (bool include_cursor : {false, true}) {
      auto state = std::make_shared<CursorTestState>();
      std::weak_ptr<CursorTestState> lifetime = state;
      CursorTestReceiver receiver;
      webrtc::DesktopAndCursorComposer* composer = nullptr;
      auto pipeline = with_cursor_composition(
          std::make_unique<CursorTestCapturer>(state), include_cursor,
          [&composer](std::unique_ptr<webrtc::DesktopCapturer> raw) {
            auto result = webrtc::DesktopAndCursorComposer::CreateWithoutMouseCursorMonitor(std::move(raw));
            composer = result.get();
            return result;
          });
      if ((composer != nullptr) != include_cursor) return false;
      if (cycle % 3 == 0) {
        // Partial initialization / cancelled source selection through the actual bridge owner.
        DesktopCapturer bridge(std::move(pipeline));
        if (bridge.select_source(0)) return false;
      } else {
        if (!pipeline->SelectSource(1)) return false;
        pipeline->Start(&receiver);
        if (composer) {
          auto image = std::make_unique<CursorTestFrame>(webrtc::DesktopSize(2, 2), state);
          std::memset(image->data(), 255, image->stride() * 2);
          composer->OnMouseCursor(new webrtc::MouseCursor(std::move(image), webrtc::DesktopVector(1, 1)));
          composer->OnMouseCursorPosition(webrtc::DesktopVector(18, 34));
        }
        pipeline->CaptureFrame();
        if (receiver.pixel != (include_cursor ? 255 : 0)) return false;
        // A backend that already embeds the cursor must not get a second one.
        state->embedded = true; pipeline->CaptureFrame();
        if (receiver.pixel != 0) return false;
        state->embedded = false; state->occluded = true; pipeline->CaptureFrame();
        if (receiver.pixel != 0) return false;
        state->occluded = false;
        if (composer) composer->OnMouseCursorPosition(webrtc::DesktopVector(100, 100));
        pipeline->CaptureFrame();
        if (receiver.pixel != 0) return false;
        state->result = Result::ERROR_TEMPORARY; pipeline->CaptureFrame();
        if (receiver.result != Result::ERROR_TEMPORARY || receiver.pixel != -1) return false;
        state->result = Result::ERROR_PERMANENT; pipeline->CaptureFrame();
        if (receiver.result != Result::ERROR_PERMANENT || receiver.pixel != -1) return false;
        pipeline.reset();
      }
      if (state->frames != 0 || state->destroyed != 1) return false;
      state.reset();
      if (!lifetime.expired()) return false;
    }
  }
  return true;
}
#endif
}  // namespace livekit_ffi
