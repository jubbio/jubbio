use gpui::BackgroundExecutor;
use livekit::options::audio::MUSIC_HIGH_QUALITY;
use livekit::rtc_engine::lk_runtime::LkRuntime;
use livekit::track::LocalAudioTrack;
use livekit::webrtc::ice_candidate::IceCandidate;
use livekit::webrtc::media_stream_track::MediaStreamTrack;
use livekit::webrtc::peer_connection::{AnswerOptions, OfferOptions, PeerConnection, PeerConnectionState};
use livekit::webrtc::rtp_parameters::RtpEncodingParameters;
use livekit::webrtc::rtp_transceiver::{RtpTransceiverDirection, RtpTransceiverInit};
use livekit::{AudioProcessingOptions, PlatformAudio, PlayoutDeviceId, RecordingDeviceId};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};

#[cfg(windows)]
#[path = "../../../../src/voice/windows_default_audio.rs"]
mod windows_default_audio;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone, Copy, PartialEq)]
pub struct Settings {
    pub rnnoise: bool,
    pub input_volume: f32,
    pub output_volume: f32,
    pub bitrate_kbps: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            rnnoise: true,
            input_volume: 100.0,
            output_volume: 100.0,
            bitrate_kbps: MUSIC_HIGH_QUALITY.encoding.max_bitrate / 1000,
        }
    }
}

impl Settings {
    pub fn apply_capture(self) {
        let gain_percent = self.input_volume.clamp(0.0, 200.0).round() as u32;
        webrtc_sys::audio_track::ffi::configure_native_microphone(gain_percent, self.rnnoise);
    }
}

pub struct Devices {
    pub inputs: Vec<(String, String)>,
    pub outputs: Vec<(String, String)>,
}

pub fn devices() -> Result<Devices> {
    let audio = PlatformAudio::new()?;
    audio.stop_recording()?;
    Ok(Devices {
        inputs: audio
            .recording_devices()
            .map(|device| (device.id.as_str().into(), device.name))
            .collect(),
        outputs: audio
            .playout_devices()
            .map(|device| (device.id.as_str().into(), device.name))
            .collect(),
    })
}

fn select_devices(audio: &PlatformAudio, input: Option<&str>, output: Option<&str>) -> Result<()> {
    #[cfg(windows)]
    let (default_input, default_output);
    #[cfg(windows)]
    let (input, output) = (
        match input {
            Some(input) => Some(input),
            None => {
                default_input = windows_default_audio::system_default(true)?;
                Some(default_input.as_str())
            }
        },
        match output {
            Some(output) => Some(output),
            None => {
                default_output = windows_default_audio::system_default(false)?;
                Some(default_output.as_str())
            }
        },
    );
    match input {
        Some(input) => audio.switch_recording_device(&RecordingDeviceId::from_unchecked_guid(input))?,
        None => audio.switch_recording_device_by_index(0)?,
    }
    match output {
        Some(output) => audio.switch_playout_device(&PlayoutDeviceId::from_unchecked_guid(output))?,
        None => audio.switch_playout_device_by_index(0)?,
    }
    Ok(())
}

pub async fn run(
    executor: BackgroundExecutor,
    input: Option<String>,
    output: Option<String>,
    mut stop: oneshot::Receiver<()>,
    ready: oneshot::Sender<()>,
    mut changes: watch::Receiver<Settings>,
) -> Result<()> {
    let mut applied = *changes.borrow_and_update();
    let session = tokio::select! {
        result = Session::start(input.as_deref(), output.as_deref(), applied) => result?,
        _ = &mut stop => return Ok(()),
        _ = executor.timer(Duration::from_secs(12)) => return Err("Yerel ses bağlantısı zaman aşımına uğradı.".into()),
    };
    if ready.send(()).is_ok() {
        loop {
            tokio::select! {
                _ = &mut stop => break,
                result = changes.changed() => {
                    if result.is_err() { break; }
                    let settings = *changes.borrow_and_update();
                    session.update_settings(applied, settings)?;
                    applied = settings;
                }
            }
        }
    }
    drop(session);
    Ok(())
}

struct Session {
    audio: PlatformAudio,
    peers: Vec<PeerConnection>,
}

enum PeerEvent {
    Candidate {
        destination: usize,
        candidate: IceCandidate,
    },
    StateChanged,
}

impl Session {
    async fn start(input: Option<&str>, output: Option<&str>, settings: Settings) -> Result<Self> {
        settings.apply_capture();
        let session = Self {
            audio: PlatformAudio::new()?,
            peers: Vec::with_capacity(2),
        };
        session.connect(input, output, settings).await
    }

    async fn connect(mut self, input: Option<&str>, output: Option<&str>, settings: Settings) -> Result<Self> {
        let audio = &self.audio;
        audio.stop_recording()?;
        select_devices(audio, input, output)?;
        audio.stop_recording()?;

        // Both peers run in this process with no STUN/TURN servers.
        audio.configure_audio_processing(AudioProcessingOptions {
            echo_cancellation: false,
            noise_suppression: false,
            auto_gain_control: false,
            prefer_hardware_processing: false,
        })?;
        let runtime = LkRuntime::instance();
        let factory = runtime.pc_factory();
        let (tx, mut events) = mpsc::unbounded_channel();
        for index in 0..2 {
            let peer = factory.create_peer_connection(Default::default())?;
            let candidates = tx.clone();
            peer.on_ice_candidate(Some(Box::new(move |candidate| {
                let _ = candidates.send(PeerEvent::Candidate {
                    destination: 1 - index,
                    candidate,
                });
            })));
            let states = tx.clone();
            peer.on_connection_state_change(Some(Box::new(move |_| {
                let _ = states.send(PeerEvent::StateChanged);
            })));
            self.peers.push(peer);
        }
        let sender = &self.peers[0];
        let receiver = &self.peers[1];
        let microphone = LocalAudioTrack::create_audio_track("microphone", audio.rtc_source());
        sender.add_transceiver(
            MediaStreamTrack::Audio(microphone.rtc_track()),
            RtpTransceiverInit {
                direction: RtpTransceiverDirection::SendOnly,
                stream_ids: vec!["microphone-test".to_owned()],
                send_encodings: vec![RtpEncodingParameters {
                    max_bitrate: Some(settings.bitrate_kbps * 1000),
                    ..Default::default()
                }],
            },
        )?;

        let offer = sender.create_offer(OfferOptions::default()).await?;
        sender.set_local_description(offer.clone()).await?;
        receiver.set_remote_description(offer).await?;
        let answer = receiver.create_answer(AnswerOptions::default()).await?;
        receiver.set_local_description(answer.clone()).await?;
        sender.set_remote_description(answer).await?;

        while let Some(event) = events.recv().await {
            if let PeerEvent::Candidate { destination, candidate } = event {
                self.peers[destination].add_ice_candidate(candidate).await?;
            }
            if self
                .peers
                .iter()
                .all(|peer| peer.connection_state() == PeerConnectionState::Connected)
            {
                self.set_output_volume(settings.output_volume)?;
                audio.start_recording()?;
                return Ok(self);
            }
            if self
                .peers
                .iter()
                .any(|peer| peer.connection_state() == PeerConnectionState::Failed)
            {
                return Err("Yerel ses bağlantısı kurulamadı.".into());
            }
        }
        Err("Yerel ses bağlantısı kapandı.".into())
    }

    fn update_settings(&self, previous: Settings, settings: Settings) -> Result<()> {
        if previous.rnnoise != settings.rnnoise || previous.input_volume != settings.input_volume {
            settings.apply_capture();
        }
        if previous.bitrate_kbps != settings.bitrate_kbps {
            let sender = self.peers[0]
                .senders()
                .into_iter()
                .next()
                .ok_or("Ses göndericisi bulunamadı.")?;
            let mut parameters = sender.parameters();
            let encoding = parameters.encodings.first_mut().ok_or("Ses kodlayıcısı bulunamadı.")?;
            encoding.max_bitrate = Some(settings.bitrate_kbps * 1000);
            sender.set_parameters(parameters)?;
        }
        if previous.output_volume != settings.output_volume {
            self.set_output_volume(settings.output_volume)?;
        }
        Ok(())
    }

    fn set_output_volume(&self, volume: f32) -> Result<()> {
        let track = self.peers[1]
            .receivers()
            .into_iter()
            .find_map(|receiver| receiver.track())
            .ok_or("Yerel ses parçası bulunamadı.")?;
        if !webrtc_sys::audio_track::ffi::set_audio_track_volume(track.id(), f64::from(volume / 100.0)) {
            return Err("Dinleme seviyesi ayarlanamadı.".into());
        }
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.audio.stop_recording();
        for peer in self.peers.iter().rev() {
            peer.on_ice_candidate(None);
            peer.on_connection_state_change(None);
            peer.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use livekit::webrtc::stats::RtcStats;

    async fn receive_audio_after(session: &Session, previous_count: u64) -> u64 {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let stats = session.peers[1].get_stats().await.expect("receiver stats");
                if let Some(count) = stats.iter().find_map(|stat| match stat {
                    RtcStats::InboundRtp(rtp) if rtp.stream.kind == "audio"
                        && rtp.inbound.total_samples_received > previous_count =>
                        Some(rtp.inbound.total_samples_received),
                    _ => None,
                }) {
                    return count;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }).await.expect("decoded audio")
    }

    #[tokio::test]
    #[ignore = "requires a microphone and audio output"]
    async fn receives_local_microphone_audio_after_restart() {
        use webrtc_sys::audio_track::{enable_microphone_noise_measurement, microphone_noise_stats};

        enable_microphone_noise_measurement();
        let initial = Settings::default();
        initial.apply_capture();
        let devices = devices().expect("audio devices");
        let (input, _) = devices
            .inputs
            .iter()
            .find(|(_, name)| name.contains("Realtek"))
            .or_else(|| devices.inputs.first())
            .expect("microphone");
        assert!(Session::start(Some("invalid-test-input"), None, initial).await.is_err());
        for input in [None, Some(input.as_str())] {
            let before = microphone_noise_stats();
            let session = tokio::time::timeout(Duration::from_secs(12), Session::start(input, None, initial))
                .await
                .expect("connection timeout")
                .expect("loopback session");
            let count = receive_audio_after(&session, 24000).await;
            let filtered = microphone_noise_stats();
            assert!(filtered.processed > before.processed, "Native RNNoise did not see any microphone frames");
            assert_eq!(filtered.unsupported, before.unsupported, "Native RNNoise bypassed the input format");
            eprintln!("RNNoise processed {} frames, input energy {}, output energy {}",
                filtered.processed - before.processed, filtered.input_energy - before.input_energy,
                filtered.output_energy - before.output_energy);
            let changed = Settings {
                rnnoise: false,
                input_volume: 70.0,
                output_volume: 30.0,
                bitrate_kbps: 32,
            };
            session.update_settings(initial, changed).expect("live settings");
            let after_toggle = microphone_noise_stats();
            let count = receive_audio_after(&session, count + 1920).await;
            assert!(microphone_noise_stats().processed <= after_toggle.processed + 1);
            assert_eq!(
                session.peers[0].senders()[0].parameters().encodings[0].max_bitrate,
                Some(32000)
            );
            session
                .update_settings(changed, initial)
                .expect("restore live settings");
            receive_audio_after(&session, count + 1920).await;
            assert!(microphone_noise_stats().processed > after_toggle.processed + 1);
            assert_eq!(
                session.peers[0].senders()[0].parameters().encodings[0].max_bitrate,
                Some(initial.bitrate_kbps * 1000)
            );
            drop(session);
        }
    }
}
