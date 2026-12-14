//! Linux: the sound of every application except this one, through PulseAudio's tools (they exist on PipeWire systems too,
//! through `pipewire-pulse`). `pactl` lists the playing streams; for each one that is not ours a `parec --monitor-stream`
//! records just that stream, and the recordings are mixed in 10 ms steps.
use super::{Chunks, CHANNELS, CHUNK, CHUNK_LIMIT};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One playing stream of an application (`pactl list sink-inputs`).
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct SinkInput {
    pub index: u32,
    pub sink: u32,
    pub pid: Option<u32>,
}

/// Parses `pactl list sink-inputs`: blocks that start with `Sink Input #n`, a `Sink: m` line and the
/// `application.process.id = "pid"` property.
pub fn parse_sink_inputs(text: &str) -> Vec<SinkInput> {
    let mut inputs: Vec<SinkInput> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Sink Input #") {
            if let Ok(index) = rest.trim().parse() {
                inputs.push(SinkInput { index, sink: 0, pid: None });
            }
        } else if let Some(current) = inputs.last_mut() {
            if let Some(rest) = trimmed.strip_prefix("Sink:") {
                current.sink = rest.trim().parse().unwrap_or(0);
            } else if let Some(rest) = trimmed.strip_prefix("application.process.id =") {
                current.pid = rest.trim().trim_matches('"').parse().ok();
            }
        }
    }
    inputs
}

/// Parses `pactl list sinks short` (`index<TAB>name<TAB>driver…`): sink index → name.
pub fn parse_sinks(text: &str) -> HashMap<u32, String> {
    text.lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let index = columns.next()?.trim().parse().ok()?;
            let name = columns.next()?.trim();
            (!name.is_empty()).then(|| (index, name.to_owned()))
        })
        .collect()
}

/// The streams to record: everything playing that does not belong to `own_pid`.
pub fn wanted(inputs: &[SinkInput], own_pid: u32) -> Vec<SinkInput> {
    // With a child publisher, the speaker belongs to the parent. Never
    // record a stream whose owner cannot be verified.
    let worker = std::process::id();
    inputs.iter().filter(|input| input.pid.is_some_and(|pid| pid != 0 && pid != own_pid && pid != worker)).cloned().collect()
}

/// One 10 ms mixing step: `count` samples taken from every queue (a queue that runs short counts as silence), summed
/// with saturation.
pub fn mix(queues: &mut HashMap<u32, VecDeque<i16>>, count: usize) -> Vec<i16> {
    let mut sum = vec![0i32; count];
    for queue in queues.values_mut() {
        for slot in sum.iter_mut() {
            match queue.pop_front() {
                Some(sample) => *slot += i32::from(sample),
                None => break,
            }
        }
    }
    sum.into_iter().map(|value| value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16).collect()
}

fn pactl(args: &[&str]) -> Option<String> {
    let output = Command::new("pactl").env("LC_ALL","C").args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

struct Recording {
    child: Child,
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A running capture; dropping it stops the recorders.
pub struct DesktopAudio {
    stop: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Drop for DesktopAudio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl DesktopAudio {
    /// `None` when `pactl` / `parec` are missing or the sound server does not answer.
    pub fn start(chunks: Chunks) -> Option<Self> {
        Self::excluding(chunks, std::process::id())
    }

    pub(crate) fn excluding(chunks: Chunks, voice_pid: u32) -> Option<Self> {
        pactl(&["info"])?;
        Command::new("parec").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().ok()?;
        let stop = Arc::new(AtomicBool::new(false));
        let queues: Arc<Mutex<HashMap<u32, VecDeque<i16>>>> = Arc::new(Mutex::new(HashMap::new()));
        let mut threads = Vec::new();

        // the mixer: every 10 ms one chunk goes out, silence when nothing plays
        {
            let (stop, queues) = (stop.clone(), queues.clone());
            threads.push(
                std::thread::Builder::new()
                    .name("jubbio-desktop-mix".into())
                    .spawn(move || {
                        let step = Duration::from_millis(10);
                        let mut next = Instant::now() + step;
                        while !stop.load(Ordering::Acquire) {
                            let chunk = {
                                let mut queues = queues.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                                mix(&mut queues, CHUNK * CHANNELS as usize)
                            };
                            if chunks.send(chunk).is_err() {
                                return;
                            }
                            let now = Instant::now();
                            if next <= now { next = now + step; }
                            std::thread::sleep(next - now);
                            next += step;
                        }
                    })
                    .ok()?,
            );
        }

        // the watcher: starts a recorder for every stream that appears, drops the ones that went
        {
            let (stop, queues) = (stop.clone(), queues);
            threads.push(
                std::thread::Builder::new()
                    .name("jubbio-desktop-watch".into())
                    .spawn(move || {
                        let own = voice_pid;
                        let mut recordings: HashMap<u32, Recording> = HashMap::new();
                        while !stop.load(Ordering::Acquire) {
                            let inputs = pactl(&["list", "sink-inputs"]).map(|text| parse_sink_inputs(&text)).unwrap_or_default();
                            let sinks = pactl(&["list", "sinks", "short"]).map(|text| parse_sinks(&text)).unwrap_or_default();
                            let wanted = wanted(&inputs, own);
                            recordings.retain(|index, _| wanted.iter().any(|input| input.index == *index));
                            for input in &wanted {
                                if recordings.contains_key(&input.index) {
                                    continue;
                                }
                                let Some(sink) = sinks.get(&input.sink) else { continue };
                                let spawned = Command::new("parec")
                                    .args([
                                        "--raw",
                                        "--format=s16le",
                                        "--rate=48000",
                                        "--channels=2",
                                        "--latency-msec=20",
                                        &format!("--device={sink}.monitor"),
                                        &format!("--monitor-stream={}", input.index),
                                    ])
                                    .stdout(Stdio::piped())
                                    .stderr(Stdio::null())
                                    .stdin(Stdio::null())
                                    .spawn();
                                let Ok(mut child) = spawned else { continue };
                                let Some(mut out) = child.stdout.take() else { continue };
                                let (queues, stop, index) = (queues.clone(), stop.clone(), input.index);
                                let _ = std::thread::Builder::new().name("jubbio-desktop-read".into()).spawn(move || {
                                    // Prime a single 10 ms block of headroom before
                                    // the mixer and parec start running on separate clocks.
                                    let block = CHUNK * CHANNELS as usize * 2;
                                    let mut buffer = vec![0u8; 2 * block];
                                    while !stop.load(Ordering::Acquire) {
                                        if out.read_exact(&mut buffer).is_err() { break; }
                                        let mut queues = queues.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                                        let queue = queues.entry(index).or_default();
                                        queue.extend(buffer.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])));
                                        buffer.truncate(block);
                                        let keep = CHUNK * CHANNELS as usize * CHUNK_LIMIT;
                                        while queue.len() > keep {
                                            queue.pop_front();
                                        }
                                    }
                                    queues.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&index);
                                });
                                recordings.insert(input.index, Recording { child });
                            }
                            for _ in 0..10 {
                                if stop.load(Ordering::Acquire) {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(100));
                            }
                        }
                    })
                    .ok()?,
            );
        }
        Some(Self { stop, threads })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINK_INPUTS: &str = "Sink Input #52\n\tDriver: PipeWire\n\tOwner Module: 4294967295\n\tSink: 3\n\tProperties:\n\t\tapplication.name = \"Firefox\"\n\t\tapplication.process.id = \"2210\"\n\nSink Input #61\n\tDriver: PipeWire\n\tSink: 3\n\tProperties:\n\t\tapplication.process.id = \"4096\"\n\nSink Input #70\n\tSink: 5\n\tProperties:\n\t\tmedia.name = \"x\"\n";

    #[test]
    fn the_playing_streams_are_read_from_pactl() {
        let inputs = parse_sink_inputs(SINK_INPUTS);
        assert_eq!(inputs.len(), 3);
        assert_eq!(inputs[0], SinkInput { index: 52, sink: 3, pid: Some(2210) });
        assert_eq!(inputs[2], SinkInput { index: 70, sink: 5, pid: None });
    }

    #[test]
    fn this_app_is_left_out() {
        let inputs = parse_sink_inputs(SINK_INPUTS);
        let others = wanted(&inputs, 4096);
        assert_eq!(others.iter().map(|input| input.index).collect::<Vec<_>>(), vec![52]);
        let worker = SinkInput { index: 5, sink: 1, pid: Some(std::process::id()) };
        assert!(wanted(&[worker], 4096).is_empty());
    }

    #[test]
    fn sinks_map_to_their_names() {
        let sinks = parse_sinks("3\talsa_output.pci-0000_00_1f.3.analog-stereo\tPipeWire\ts32le 2ch 48000Hz\tRUNNING\n5\tbluez_output.x\tPipeWire\ts16le 2ch 44100Hz\tIDLE\n");
        assert_eq!(sinks.get(&3).map(String::as_str), Some("alsa_output.pci-0000_00_1f.3.analog-stereo"));
        assert_eq!(sinks.len(), 2);
    }

    #[test]
    fn mixing_sums_streams_and_saturates() {
        let mut queues: HashMap<u32, VecDeque<i16>> = HashMap::new();
        queues.insert(1, VecDeque::from(vec![100, 30000, -5]));
        queues.insert(2, VecDeque::from(vec![50, 30000]));
        let mixed = mix(&mut queues, 4);
        assert_eq!(mixed, vec![150, i16::MAX, -5, 0]);
    }
}
