//! Audio device lists from LiveKit's platform ADM (the same device set the media session uses), so a
//! saved id can actually be selected in `engine.rs`.

#[cfg(any(target_os = "linux", test))]
pub(crate) mod pulse;

#[derive(Clone, Default)]
pub struct Devices {
    pub inputs: Vec<(String, String)>,
    pub outputs: Vec<(String, String)>,
    #[cfg(target_os = "linux")]
    pulse_sources: Vec<(String, String)>,
}

impl Devices {
    pub fn name(&self, input: bool, id: &str) -> Option<&str> {
        let list = if input { &self.inputs } else { &self.outputs };
        list.iter()
            .find(|(device, _)| device == id)
            .map(|(_, name)| name.as_str())
    }
}

#[cfg(windows)]
#[path = "windows_default_audio.rs"]
mod windows_default_audio;
#[cfg(windows)]
pub use windows_default_audio::system_default;

/// Blocking: initializing the ADM can take a moment on a cold audio service, so call it off-thread.
pub fn enumerate() -> Result<Devices, ()> {
    use livekit::prelude::PlatformAudio;
    let audio = PlatformAudio::new().map_err(|_| ())?;
    let devices = Devices {
        inputs: audio
            .recording_devices()
            .map(|device| (device.id.as_str().to_owned(), device.name))
            .collect(),
        outputs: audio
            .playout_devices()
            .map(|device| (device.id.as_str().to_owned(), device.name))
            .collect(),
        // Resolve PulseAudio descriptions during device discovery, off the recording hot path.
        #[cfg(target_os = "linux")]
        pulse_sources: pulse::sources(),
    };
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(devices.clone());
    Ok(devices)
}

// PlatformAudio uses opaque ids, CPAL 0.15 exposes only device names. Keep
// the latest mapping from either settings panel, also for the SFX workers.
static CACHE: std::sync::Mutex<Option<Devices>> = std::sync::Mutex::new(None);
static OUTPUT_ID: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn set_output(id: &str) {
    *OUTPUT_ID.lock().unwrap_or_else(|e| e.into_inner()) = id.to_owned();
}

fn preferred_name(input: bool, id: &str) -> Option<String> {
    if id.is_empty() || id == super::prefs::DEFAULT { return None; }
    let cached = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(devices) = cached.as_ref() {
        return devices.name(input, id).map(str::to_owned);
    }
    drop(cached);
    enumerate().ok()?.name(input, id).map(str::to_owned)
}

/// Try the selected ALSA/CPAL input first. The recorder applies the system
/// default only after checking for a PulseAudio-only device on Linux.
pub fn selected_recording_input(id: &str) -> Option<cpal::Device> {
    use cpal::traits::HostTrait;
    let host = cpal::default_host();
    preferred_name(true, id)
        .and_then(|name| super::mic_test::pick(host.input_devices().ok(), Some(&name)))
}

#[cfg(target_os = "linux")]
pub fn pulse_source(id: &str) -> Option<String> {
    if id.is_empty() || id == super::prefs::DEFAULT { return None; }
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let devices = cache.as_ref()?;
    pulse::source_named(&devices.pulse_sources, id, devices.name(true, id)?).map(str::to_owned)
}

pub fn playback_output() -> Option<cpal::Device> {
    use cpal::traits::HostTrait;
    let host = cpal::default_host();
    let id = OUTPUT_ID.lock().unwrap_or_else(|e| e.into_inner()).clone();
    preferred_name(false, &id)
        .and_then(|name| super::mic_test::pick(host.output_devices().ok(), Some(&name)))
        .or_else(|| host.default_output_device())
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    #[ignore = "opens a silent Windows output stream; requires audio hardware and Windows 10 build 20348+"]
    fn windows_non_ducking_playout_lifecycle() {
        unsafe extern "C" {
            fn jubbio_probe_non_ducking_playout() -> i32;
        }
        // Native probe checks the policy on each actual IAudioClient, exercises
        // stop/reinitialize/drop, checks for uninterrupted output during slow
        // capture setup, and checks process handle count after teardown.
        assert_eq!(unsafe { jubbio_probe_non_ducking_playout() }, 0);
        let input = super::system_default(true).expect("default microphone ID");
        let output = super::system_default(false).expect("default output ID");
        assert!(!input.is_empty() && !output.is_empty());
    }

    /// Opens every recording device the ADM offers and prints whether capture starts on it.
    #[test]
    #[ignore = "requires an audio device"]
    fn probe_recording_devices() {
        use livekit::prelude::PlatformAudio;
        let audio = PlatformAudio::new().expect("platform audio");
        #[cfg(windows)]
        println!("system default capture endpoint: {:?}", super::system_default(true));
        let devices: Vec<_> = audio.recording_devices().collect();
        for device in &devices {
            let switched = audio.switch_recording_device(&device.id);
            let started = audio.start_recording();
            println!("#{} {:?} switch={:?} start={:?}", device.index, device.name, switched, started);
            let _ = audio.stop_recording();
        }
        println!("{} devices", devices.len());
    }

    /// Live audio hardware only: `cargo test -- --ignored`.
    #[test]
    #[ignore = "requires an audio device"]
    fn enumerates_the_platform_adm() {
        let devices = super::enumerate().expect("platform audio");
        assert!(devices
            .inputs
            .iter()
            .all(|(id, name)| !id.is_empty() && !name.is_empty()));
        assert!(devices
            .outputs
            .iter()
            .all(|(id, name)| !id.is_empty() && !name.is_empty()));
    }
}
