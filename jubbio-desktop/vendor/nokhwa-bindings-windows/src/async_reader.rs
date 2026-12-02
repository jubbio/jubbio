//! Reader -> callback -> weak queue. The queue never owns the COM reader/callback.
use crate::read_queue::ReadQueue;
use std::{cell::RefCell, sync::{Arc, Weak}};
use windows::{core::{implement, HRESULT, Ref, Result}, Win32::Media::MediaFoundation::{
    IMFMediaEvent, IMFMediaBuffer, IMFSample, IMFSourceReaderCallback, IMFSourceReaderCallback_Impl,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR,
}};

// Only owned bytes cross the callback/worker boundary; no COM sample crosses apartments.
pub(crate) type CameraSample = (Vec<u8>, i64);
thread_local! {
    static CURRENT: RefCell<Option<Arc<ReadQueue<CameraSample>>>> = const { RefCell::new(None) };
}

/// Cancels the pending frame wait without calling COM or waiting for the driver.
#[derive(Clone)]
pub struct ReadCancellation(Arc<ReadQueue<CameraSample>>);
impl Default for ReadCancellation {
    fn default() -> Self { Self::new() }
}
impl ReadCancellation {
    pub fn new() -> Self { Self(Arc::new(ReadQueue::new())) }
    pub fn cancel(&self) { self.0.cancel(); }
    /// Install on the capture worker before constructing a nokhwa camera.
    pub fn enter(&self) -> ReadCancellationScope {
        ReadCancellationScope { previous: CURRENT.with(|slot| slot.replace(Some(self.0.clone()))), _same_thread: std::marker::PhantomData }
    }
}
/// A worker-local scope; restore it on the same thread where it was entered.
pub struct ReadCancellationScope {
    previous: Option<Arc<ReadQueue<CameraSample>>>,
    _same_thread: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl Drop for ReadCancellationScope {
    fn drop(&mut self) { CURRENT.with(|slot| slot.replace(self.previous.take())); }
}

#[implement(IMFSourceReaderCallback)]
struct ReaderCallback { queue: Weak<ReadQueue<CameraSample>> }
impl IMFSourceReaderCallback_Impl for ReaderCallback_Impl {
    fn OnReadSample(&self, status: HRESULT, _: u32, flags: u32, timestamp: i64, sample: Ref<IMFSample>) -> Result<()> {
        if let Some(queue) = self.queue.upgrade() {
            let result = if status.is_err() {
                Err(format!("Camera read failed: {status:?}"))
            } else if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                Err("Camera stream ended or the device failed".into())
            } else {
                sample.as_ref().map(|sample| copy_sample(sample).map(|bytes| (bytes, timestamp))).transpose()
            };
            queue.complete(result);
        }
        Ok(())
    }
    fn OnFlush(&self, _: u32) -> Result<()> {
        if let Some(queue) = self.queue.upgrade() { queue.cancel(); }
        Ok(())
    }
    fn OnEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> Result<()> { Ok(()) }
}

fn copy_sample(sample: &IMFSample) -> std::result::Result<Vec<u8>, String> {
    struct Locked(IMFMediaBuffer);
    impl Drop for Locked {
        fn drop(&mut self) { unsafe { let _ = self.0.Unlock(); } }
    }
    let buffer = unsafe { sample.ConvertToContiguousBuffer() }.map_err(|error| error.to_string())?;
    let mut data = std::ptr::null_mut();
    let mut length = 0;
    unsafe { buffer.Lock(&mut data, None, Some(&mut length)) }.map_err(|error| error.to_string())?;
    let _unlock = Locked(buffer);
    if data.is_null() || length == 0 || length as u64 > 8192 * 8192 * 4 {
        return Err("Invalid camera sample size".into());
    }
    Ok(unsafe { std::slice::from_raw_parts(data, length as usize) }.to_vec())
}

pub(crate) fn callback() -> (Arc<ReadQueue<CameraSample>>, IMFSourceReaderCallback) {
    let queue = CURRENT.with(|slot| slot.borrow().clone()).unwrap_or_else(|| Arc::new(ReadQueue::new()));
    let callback = ReaderCallback { queue: Arc::downgrade(&queue) }.into();
    (queue, callback)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callback_does_not_retain_the_session_and_late_completion_is_safe() {
        for _ in 0..24 {
            let cancel = ReadCancellation::new();
            let scope = cancel.enter();
            let (queue, callback) = callback();
            let lifetime = Arc::downgrade(&queue);
            queue.begin().unwrap();
            cancel.cancel();
            assert!(queue.wait(std::time::Instant::now()).is_err());
            drop(queue); drop(scope); drop(cancel);
            assert!(lifetime.upgrade().is_none());
            unsafe { callback.OnReadSample(HRESULT(0), 0, 0, 0, None).unwrap(); callback.OnFlush(0).unwrap(); }
            drop(callback);
        }
    }
}
