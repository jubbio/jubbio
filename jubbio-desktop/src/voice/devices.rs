//! Audio device lists from LiveKit's platform ADM (the same device set the media session uses), so a
//! saved id can actually be selected in `engine.rs`.
#[derive(Clone, Default)]
pub struct Devices {
    pub inputs: Vec<(String, String)>,
    pub outputs: Vec<(String, String)>,
}

impl Devices {
    pub fn name(&self, input: bool, id: &str) -> Option<&str> {
        let list = if input { &self.inputs } else { &self.outputs };
        list.iter()
            .find(|(device, _)| device == id)
            .map(|(_, name)| name.as_str())
    }
}

/// Resolve the normal Windows default, rather than the communications endpoint
/// or the first device in an enumeration (which need not be the default).
#[cfg(windows)]
pub fn system_default(input: bool) -> Result<String, String> {
    use windows::Win32::{Media::Audio::*, System::Com::*};
    struct ComGuard;
    impl Drop for ComGuard {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED);
        // An existing STA apartment can also enumerate endpoints. Only balance
        // CoInitializeEx when this call succeeded (including S_FALSE).
        let _guard = initialized.is_ok().then(|| ComGuard);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let endpoint = enumerator
            .GetDefaultAudioEndpoint(if input { eCapture } else { eRender }, eConsole)
            .map_err(|e| e.to_string())?;
        let id = endpoint.GetId().map_err(|e| e.to_string())?;
        let result = id.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(id.0.cast()));
        result
    }
}

/// Blocking: initializing the ADM can take a moment on a cold audio service, so call it off-thread.
pub fn enumerate() -> Result<Devices, ()> {
    use livekit::prelude::PlatformAudio;
    let audio = PlatformAudio::new().map_err(|_| ())?;
    Ok(Devices {
        inputs: audio
            .recording_devices()
            .map(|device| (device.id.as_str().to_owned(), device.name))
            .collect(),
        outputs: audio
            .playout_devices()
            .map(|device| (device.id.as_str().to_owned(), device.name))
            .collect(),
    })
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
        // stop/reinitialize/drop, and checks process handle count after teardown.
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
