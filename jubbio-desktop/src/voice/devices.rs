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

#[cfg(windows)]
#[path = "windows_default_audio.rs"]
mod windows_default_audio;
#[cfg(windows)]
pub use windows_default_audio::system_default;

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

/// The devices picked in the settings for everything that plays or records outside a call (voice messages, sounds, the
/// soundboard): `[input, output]`, each the id and, once the audio service answered, the name `cpal` finds it by.
static SELECTED: std::sync::Mutex<[(String, Option<String>); 2]> =
    std::sync::Mutex::new([(String::new(), None), (String::new(), None)]);

fn selected() -> std::sync::MutexGuard<'static, [(String, Option<String>); 2]> {
    SELECTED.lock().unwrap_or_else(|error| error.into_inner())
}

/// Follows the selection. The names are looked up off-thread; until then the system default is used.
pub(crate) fn select(input: &str, output: &str) {
    let mut wanted = false;
    for (slot, id) in selected().iter_mut().zip([input, output]) {
        if slot.0 != id {
            *slot = (id.to_owned(), None);
        }
        wanted |= slot.1.is_none() && !matches!(id, "" | super::prefs::DEFAULT);
    }
    if !wanted || cfg!(test) {
        return;
    }
    let _ = std::thread::Builder::new().name("jubbio-audio-names".into()).spawn(|| {
        let Ok(devices) = enumerate() else { return };
        for (slot, input) in selected().iter_mut().zip([true, false]) {
            if let Some(name) = devices.name(input, &slot.0).map(str::to_owned) {
                slot.1 = Some(name);
            }
        }
    });
}

fn selected_name(input: bool) -> Option<String> {
    selected()[usize::from(!input)].1.clone()
}

/// The selected microphone, or the system default when it is not there.
pub(crate) fn input_device(host: &cpal::Host) -> Option<cpal::Device> {
    use cpal::traits::HostTrait;
    // cpal uses ALSA on Linux, which knows none of PulseAudio's devices: `route_recording` moves the stream instead
    let name = if cfg!(target_os = "linux") { None } else { selected_name(true) };
    name.and_then(|name| super::mic_test::pick(host.input_devices().ok(), Some(&name)))
        .or_else(|| host.default_input_device())
}

/// The selected speaker, or the system default when it is not there (always on Linux, see `input_device`).
pub(crate) fn output_device(host: &cpal::Host) -> Option<cpal::Device> {
    use cpal::traits::HostTrait;
    let name = if cfg!(target_os = "linux") { None } else { selected_name(false) };
    name.and_then(|name| super::mic_test::pick(host.output_devices().ok(), Some(&name)))
        .or_else(|| host.default_output_device())
}

/// Moves the recording this process just started through ALSA to the selected PulseAudio (or PipeWire) source.
/// Without `pactl` or without that source it stays on the system default.
#[cfg(target_os = "linux")]
pub(crate) fn route_recording() {
    let Some(name) = selected_name(true) else { return };
    let _ = std::thread::Builder::new().name("jubbio-audio-route".into()).spawn(move || {
        let pactl = |args: &[&str]| {
            std::process::Command::new("pactl").env("LC_ALL", "C").args(args).output().ok()
                .filter(|output| output.status.success())
                .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        };
        let Some(source) = pactl(&["list", "sources"]).and_then(|text| source_named(&text, &name)) else { return };
        // the sound server lists the stream a moment after it was opened
        for _ in 0..10 {
            let Some(text) = pactl(&["list", "source-outputs"]) else { return };
            let streams = alsa_recordings_of(&text, std::process::id());
            if !streams.is_empty() {
                for stream in streams {
                    let _ = pactl(&["move-source-output", &stream, &source]);
                }
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    });
}

/// The `Name:` of the source with this `Description:` in `pactl list sources`.
#[cfg(target_os = "linux")]
fn source_named(text: &str, description: &str) -> Option<String> {
    let mut name = None;
    for line in text.lines().map(str::trim) {
        if let Some(value) = line.strip_prefix("Name: ") {
            name = Some(value);
        } else if line.strip_prefix("Description: ") == Some(description) {
            return name.map(str::to_owned);
        }
    }
    None
}

/// The recordings in `pactl list source-outputs` that this process opened through ALSA. The microphone of a call is a
/// PulseAudio stream of its own and is left alone.
#[cfg(target_os = "linux")]
fn alsa_recordings_of(text: &str, process: u32) -> Vec<String> {
    let process = format!("application.process.id = \"{process}\"");
    text.split("Source Output #").skip(1)
        .filter(|block| {
            let mut lines = block.lines().map(str::trim);
            lines.clone().any(|line| line == process) && lines.any(|line| line.starts_with("media.name = \"ALSA"))
        })
        .filter_map(|block| block.lines().next().map(|id| id.trim().to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn the_voice_message_stream_is_found_in_the_lists_of_the_sound_server() {
        let sources = "Source #0\n\tName: alsa_input.pci\n\tDescription: Built-in Audio\nSource #1\n\tName: alsa_input.usb\n\tDescription: USB Mic\n";
        assert_eq!(super::source_named(sources, "USB Mic").as_deref(), Some("alsa_input.usb"));
        assert_eq!(super::source_named(sources, "gone"), None);
        let block = |id: u32, process: u32, media: &str| format!(
            "Source Output #{id}\n\tDriver: protocol-native.c\n\tProperties:\n\t\tmedia.name = \"{media}\"\n\t\tapplication.process.id = \"{process}\"\n\n");
        let outputs = [block(5, 42, "ALSA Capture"), block(6, 42, "recStream"), block(7, 421, "ALSA Capture")].concat();
        assert_eq!(super::alsa_recordings_of(&outputs, 42), ["5"]);
    }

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
