//! Windows: the process-loopback capture that leaves this app's own process tree out (Windows 10 2004 and later).
use super::{CHANNELS, CHUNK, SAMPLE_RATE};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use windows::core::{implement, Interface, Result as WinResult, HRESULT};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::{CoInitializeEx, IAgileObject, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, WaitForSingleObject};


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
            unknown.ok_or_else(|| windows::core::Error::from(HRESULT(-2147467261)))?.cast::<IAudioClient>()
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

impl DesktopAudio {
    /// Starts the capture; `None` when this Windows has no process loopback (before Windows 10 2004) or it fails.
    pub fn start(chunks: tokio::sync::mpsc::UnboundedSender<Vec<i16>>) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<bool>();
        let thread_stop = stop.clone();
        let thread = std::thread::Builder::new()
            .name("jubbio-desktop-audio".into())
            .spawn(move || {
                let outcome = unsafe { capture(&thread_stop, &chunks, &ready_tx) };
                if let Err(error) = outcome {
                    eprintln!("voice: desktop audio capture failed: {error}");
                    let _ = ready_tx.send(false);
                }
            })
            .ok()?;
        match ready_rx.recv_timeout(Duration::from_secs(4)) {
            Ok(true) => Some(Self { stop, thread: Some(thread) }),
            _ => {
                stop.store(true, Ordering::Release);
                let _ = thread.join();
                None
            }
        }
    }
}

unsafe fn capture(
    stop: &AtomicBool,
    chunks: &tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
    ready: &std::sync::mpsc::Sender<bool>,
) -> WinResult<()> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

    // everything except this process tree
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: GetCurrentProcessId(),
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            },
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
    let client = rx
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| windows::core::Error::from(HRESULT(-2147483638)))??;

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
        AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        2_000_000,
        0,
        &format,
        None,
    )?;
    let event: HANDLE = CreateEventW(None, false, false, None)?;
    client.SetEventHandle(event)?;
    let reader: IAudioCaptureClient = client.GetService()?;
    client.Start()?;
    let _ = ready.send(true);

    let mut pending: Vec<i16> = Vec::with_capacity(CHUNK * CHANNELS as usize * 4);
    while !stop.load(Ordering::Acquire) {
        if WaitForSingleObject(event, 100) != WAIT_OBJECT_0 {
            continue;
        }
        loop {
            let available = reader.GetNextPacketSize()?;
            if available == 0 {
                break;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let (mut frames, mut flags) = (0u32, 0u32);
            reader.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            let samples = frames as usize * CHANNELS as usize;
            if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                pending.extend(std::iter::repeat(0i16).take(samples));
            } else {
                pending.extend_from_slice(std::slice::from_raw_parts(data as *const i16, samples));
            }
            reader.ReleaseBuffer(frames)?;
            while pending.len() >= CHUNK * CHANNELS as usize {
                let rest = pending.split_off(CHUNK * CHANNELS as usize);
                let chunk = std::mem::replace(&mut pending, rest);
                if chunks.send(chunk).is_err() {
                    let _ = client.Stop();
                    let _ = CloseHandle(event);
                    return Ok(());
                }
            }
        }
    }
    let _ = client.Stop();
    let _ = CloseHandle(event);
    let _: *mut c_void = std::ptr::null_mut();
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Run by hand: starts the process-loopback capture for two seconds and reports what arrived.
    #[test]
    #[ignore]
    fn captures_desktop_sound() {
        let (chunks, mut received) = tokio::sync::mpsc::unbounded_channel::<Vec<i16>>();
        let capture = super::DesktopAudio::start(chunks);
        println!("DESKTOP started={}", capture.is_some());
        std::thread::sleep(std::time::Duration::from_secs(2));
        let (mut count, mut peak) = (0usize, 0i16);
        while let Ok(chunk) = received.try_recv() {
            count += 1;
            peak = peak.max(chunk.iter().map(|s| s.saturating_abs()).max().unwrap_or(0));
        }
        println!("DESKTOP chunks={count} peak={peak}");
        drop(capture);
    }
}
