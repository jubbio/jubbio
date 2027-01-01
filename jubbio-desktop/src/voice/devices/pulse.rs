//! CPAL's Linux backend lists ALSA devices. A microphone offered by the
//! call engine may only be addressable through PulseAudio or pipewire-pulse.
#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};

#[cfg(target_os = "linux")]
pub fn sources() -> Vec<(String, String)> {
    let Ok(output) = Command::new("pactl").env("LC_ALL", "C").args(["list", "sources"]).output() else {
        return Vec::new();
    };
    if !output.status.success() { return Vec::new(); }
    parse_sources(&String::from_utf8_lossy(&output.stdout))
}

fn parse_sources(text: &str) -> Vec<(String, String)> {
    text.split("Source #").skip(1).filter_map(|block| {
        let field = |prefix| block.lines().find_map(|line| line.trim().strip_prefix(prefix));
        let name = field("Name: ")?;
        let description = field("Description: ")?;
        if name.is_empty() || name.ends_with(".monitor") || description.is_empty() { return None; }
        Some((name.to_owned(), description.to_owned()))
    }).collect()
}

pub fn source_named<'a>(sources: &'a [(String, String)], id: &str, description: &str) -> Option<&'a str> {
    if let Some((name, _)) = sources.iter().find(|(name, _)| name == id) {
        return Some(name);
    }
    // WebRTC sometimes supplies an opaque index. Two identical USB mics
    // can have the same description, so don't guess between them.
    let mut matches = sources.iter().filter(|(_, label)| label == description);
    let (name, _) = matches.next()?;
    matches.next().is_none().then_some(name)
}

#[cfg(target_os = "linux")]
pub struct Capture {
    child: Child,
    reader: Option<std::thread::JoinHandle<()>>,
}

#[cfg(target_os = "linux")]
impl Capture {
    pub fn ended(&self) -> bool {
        self.reader.as_ref().is_some_and(std::thread::JoinHandle::is_finished)
    }

    /// Open this source from the first sample. Moving a process's ALSA
    /// streams after opening would also move a concurrent microphone test.
    pub fn start(source: &str, rate: u32, mut consume: impl FnMut(&[u8]) + Send + 'static) -> Option<Self> {
        use std::io::Read;
        let child = Command::new("parec")
            .args(["--raw", "--format=s16le", "--channels=1", "--latency-msec=20"])
            .arg(format!("--rate={rate}"))
            .arg(format!("--device={source}"))
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
            .spawn().ok()?;
        let mut capture = Self { child, reader: None };
        let mut out = capture.child.stdout.take()?;
        capture.reader = Some(std::thread::Builder::new().name("jubbio-voice-message".into()).spawn(move || {
            let mut bytes = vec![0; (rate / 100).max(1) as usize * 2];
            while out.read_exact(&mut bytes).is_ok() {
                consume(&bytes);
            }
        }).ok()?);
        Some(capture)
    }
}

#[cfg(target_os = "linux")]
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() { let _ = reader.join(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selected_microphone_is_resolved_without_guessing() {
        let devices = parse_sources("Source #0\n\tName: alsa_input.pci\n\tDescription: Built-in Audio\n\
            Source #1\n\tName: alsa_input.usb\n\tDescription: USB Mic\n\
            Source #2\n\tName: speaker.monitor\n\tDescription: USB Mic\n\
            Source #3\n\tDescription: Missing name\n");
        assert_eq!(source_named(&devices, "index:1", "USB Mic"), Some("alsa_input.usb"));
        assert_eq!(source_named(&devices, "index:2", "Missing name"), None);
        assert_eq!(source_named(&devices, "index:3", "gone"), None);
        let mut twins = devices;
        twins.push(("alsa_input.usb2".into(), "USB Mic".into()));
        assert_eq!(source_named(&twins, "index:1", "USB Mic"), None);
        assert_eq!(source_named(&twins, "alsa_input.usb2", "USB Mic"), Some("alsa_input.usb2"));
    }
}
