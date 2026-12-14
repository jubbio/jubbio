//! Windows process loopback for both displays and windows. Leave the voice application out of the mix.
use super::{CHANNELS, CHUNK, SAMPLE_RATE};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{implement, Interface, Result as WinResult, HRESULT};
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, IAgileObject, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// The part of a `PROPVARIANT` the activation needs: a blob with the loopback parameters (`VT_BLOB`).
#[repr(C)]
struct BlobVariant {
    vt: u16,
    reserved: [u16; 3],
    size: u32,
    data: *mut u8,
}

#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct Completion(std::sync::mpsc::Sender<WinResult<IAudioClient>>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Completion {
    fn ActivateCompleted(&self, operation: Option<&IActivateAudioInterfaceAsyncOperation>) -> WinResult<()> {
        let result = (|| {
            let operation = operation.ok_or_else(|| windows::core::Error::from(HRESULT(-2147467261)))?;
            let mut hr = HRESULT(0);
            let mut unknown: Option<windows::core::IUnknown> = None;
            unsafe { operation.GetActivateResult(&mut hr, &mut unknown)? };
            hr.ok()?;
            unknown
                .ok_or_else(|| windows::core::Error::from(HRESULT(-2147467261)))?
                .cast::<IAudioClient>()
        })();
        let _ = self.0.send(result);
        Ok(())
    }
}

impl windows::Win32::System::Com::IAgileObject_Impl for Completion {}

/// A running desktop-sound capture; dropping it stops the thread.
pub struct DesktopAudio {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for DesktopAudio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn desktop_mix(voice_pid: u32) -> AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
        TargetProcessId: voice_pid,
        ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    }
}

impl DesktopAudio {
    pub fn start(chunks: super::Chunks) -> Option<Self> {
        Self::excluding(chunks, std::process::id())
    }

    pub(crate) fn excluding(chunks: super::Chunks, voice_pid: u32) -> Option<Self> {
        if voice_pid == 0 {
            return None;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<bool>();
        let thread_stop = stop.clone();
        let thread = std::thread::Builder::new()
            .name("jubbio-desktop-audio".into())
            .spawn(move || {
                // A device change can invalidate the loopback client. Reopen
                // on the same worker and keep the existing LiveKit publication.
                let mut ready = Some(ready_tx);
                for attempt in 0..3 {
                    if thread_stop.load(Ordering::Acquire) {
                        break;
                    }
                    match unsafe { capture(&thread_stop, &chunks, &mut ready, voice_pid) } {
                        Ok(()) => break,
                        Err(error) => {
                            eprintln!("voice: desktop audio capture failed: {error}");
                            if let Some(tx) = ready.take() {
                                let _ = tx.send(false);
                                break;
                            }
                            if attempt < 2 {
                                std::thread::sleep(Duration::from_millis(100));
                            }
                        }
                    }
                }
            })
            .ok()?;
        match ready_rx.recv_timeout(Duration::from_secs(4)) {
            Ok(true) => Some(Self {
                stop,
                thread: Some(thread),
            }),
            _ => {
                stop.store(true, Ordering::Release);
                let _ = thread.join();
                None
            }
        }
    }
}

// Collect a WASAPI wake-up before publishing. After a scheduler stall, keep
// only the newest complete 10 ms blocks, with their relative sample times.
const BLOCK: usize = CHUNK * CHANNELS as usize;

#[derive(Default)]
struct Packets {
    pcm: Vec<i16>,
}

impl Packets {
    fn append(&mut self, data: Option<&[i16]>, count: usize, discontinuity: bool) {
        if discontinuity {
            self.pcm.clear();
        }
        let excess = (self.pcm.len() + count) / BLOCK;
        let skip = excess.saturating_sub(super::CHUNK_LIMIT) * BLOCK;
        let old = skip.min(self.pcm.len());
        self.pcm.drain(..old);
        let offset = skip - old;
        if let Some(data) = data {
            self.pcm.extend_from_slice(&data[offset..]);
        } else {
            self.pcm.resize(self.pcm.len() + count - offset, 0);
        }
    }

    fn flush(&mut self, chunks: &super::Chunks, now: Instant) -> Result<(), ()> {
        let complete = self.pcm.len() / BLOCK * BLOCK;
        for (i, block) in self.pcm[..complete].chunks_exact(BLOCK).enumerate() {
            let behind = self.pcm.len() - (i + 1) * BLOCK;
            let age = Duration::from_secs_f64(behind as f64 / f64::from(SAMPLE_RATE * CHANNELS));
            chunks.send_at(now - age, block.to_vec())?;
        }
        self.pcm.drain(..complete);
        Ok(())
    }
}

struct ComApartment;
impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

struct Running<'a>(&'a IAudioClient);
impl Drop for Running<'_> {
    fn drop(&mut self) {
        let _ = unsafe { self.0.Stop() };
    }
}

unsafe fn capture(
    stop: &AtomicBool,
    chunks: &super::Chunks,
    ready: &mut Option<std::sync::mpsc::Sender<bool>>,
    voice_pid: u32,
) -> WinResult<()> {
    CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    let _com = ComApartment;
    let event: HANDLE = CreateEventW(None, false, false, None)?;
    let _event = OwnedHandle::from_raw_handle(event.0 as _);

    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: desktop_mix(voice_pid),
        },
    };
    let variant = BlobVariant {
        vt: 65, // VT_BLOB
        reserved: [0; 3],
        size: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
        data: &mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS as *mut u8,
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Completion(tx).into();
    let _operation = ActivateAudioInterfaceAsync(
        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        &IAudioClient::IID,
        Some(&variant as *const BlobVariant as *const windows::core::PROPVARIANT),
        &handler,
    )?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let client = loop {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(client) => break client?,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
            Err(_) => return Err(windows::core::Error::from(HRESULT(-2147483638))),
        }
    };

    let format = WAVEFORMATEX {
        wFormatTag: 1, // WAVE_FORMAT_PCM
        nChannels: CHANNELS as u16,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * CHANNELS * 2,
        nBlockAlign: (CHANNELS * 2) as u16,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    client.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK
            | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        2_000_000,
        0,
        &format,
        None,
    )?;
    client.SetEventHandle(event)?;
    let reader: IAudioCaptureClient = client.GetService()?;
    client.Start()?;
    let _running = Running(&client);
    if let Some(tx) = ready.take() {
        let _ = tx.send(true);
    }

    let mut pending = Packets::default();
    while !stop.load(Ordering::Acquire) {
        match WaitForSingleObject(event, 50) {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => {
                // Detect a device invalidation even when it stopped signalling.
                if reader.GetNextPacketSize()? == 0 {
                    pending.pcm.clear();
                    continue;
                }
            }
            _ => return Err(windows::core::Error::from_win32()),
        }
        while !stop.load(Ordering::Acquire) {
            let available = reader.GetNextPacketSize()?;
            if available == 0 {
                break;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let (mut frames, mut flags) = (0u32, 0u32);
            reader.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            let samples = frames as usize * CHANNELS as usize;
            let pcm = if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                None
            } else {
                Some(std::slice::from_raw_parts(data as *const i16, samples))
            };
            pending.append(
                pcm,
                samples,
                flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0,
            );
            reader.ReleaseBuffer(frames)?;
        }
        if pending.flush(chunks, Instant::now()).is_err() {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_mix_excludes_the_voice_parent_even_in_a_worker() {
        let parent = std::process::id().saturating_add(10);
        let mix = desktop_mix(parent);
        assert_eq!(mix.TargetProcessId, parent);
        assert_eq!(
            mix.ProcessLoopbackMode,
            PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE
        );
    }

    #[test]
    fn burst_keeps_fresh_blocks_and_partial_tail_with_correct_timing() {
        let (chunks, received) = super::super::channel();
        let mut buffer = Packets::default();
        let data: Vec<i16> = (0..10).flat_map(|i| std::iter::repeat(i).take(BLOCK)).collect();
        buffer.append(Some(&data[..BLOCK / 2]), BLOCK / 2, false);
        buffer.append(Some(&data[BLOCK / 2..]), data.len() - BLOCK / 2, false);
        buffer.append(None, BLOCK / 2, false);
        let now = Instant::now();
        buffer.flush(&chunks, now).unwrap();
        for i in 6..10 {
            let (t, body) = received.try_recv().unwrap();
            assert_eq!(body, vec![i as i16; BLOCK]);
            assert_eq!(now.duration_since(t), Duration::from_millis(5 + (9 - i) * 10));
        }
        assert_eq!(buffer.pcm, vec![0; BLOCK / 2]);
        buffer.append(Some(&[3; BLOCK]), BLOCK, true);
        buffer.flush(&chunks, now).unwrap();
        assert_eq!(received.try_recv().unwrap().1, vec![3; BLOCK]);
        assert!(buffer.pcm.is_empty());
        drop(received);
        buffer.append(None, BLOCK, false);
        assert!(buffer.flush(&chunks, now).is_err());
    }

    /// Run by hand: starts the process-loopback capture for two seconds and reports what arrived.
    #[test]
    #[ignore]
    fn captures_desktop_sound() {
        let (chunks, received) = super::super::channel();
        let capture = super::DesktopAudio::start(chunks);
        println!("DESKTOP started={}", capture.is_some());
        std::thread::sleep(std::time::Duration::from_secs(2));
        let (mut count, mut peak) = (0usize, 0i16);
        while let Ok((_, chunk)) = received.try_recv() {
            count += 1;
            peak = peak.max(chunk.iter().map(|s| s.saturating_abs()).max().unwrap_or(0));
        }
        println!("DESKTOP chunks={count} peak={peak}");
        drop(capture);
    }
}
