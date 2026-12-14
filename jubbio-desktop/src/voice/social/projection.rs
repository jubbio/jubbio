//! Windows room projection. Only the WebView STA owns the COM objects.
//! Two read-only mappings are reused until the size or subscription changes.
//! The page acknowledges a slot *after* WebCodecs copies its pixels.
use super::i420;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Environment12, ICoreWebView2SharedBuffer, ICoreWebView2_17,
    COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
};
use windows_core::{Interface, HSTRING};
use wry::{WebView, WebViewExtWindows};

pub(crate) enum Event {
    Start { identity: String, token: u32 },
    Ack { token: u32, seq: u32 },
    Stop { token: u32 },
    Frame,
}

struct Mapping {
    buffer: ICoreWebView2SharedBuffer,
    len: usize,
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            let _ = self.buffer.Close();
        }
    }
}

#[derive(Default)]
struct Slots {
    busy: [Option<u32>; 2],
    seq: u32,
    last: Option<u64>,
}

impl Slots {
    fn take(&mut self, id: u64) -> Option<(usize, u32)> {
        if self.last == Some(id) {
            return None;
        }
        let index = self.busy.iter().position(Option::is_none)?;
        self.seq = self.seq.wrapping_add(1);
        self.busy[index] = Some(self.seq);
        self.last = Some(id);
        Some((index, self.seq))
    }
    fn release(&mut self, seq: u32) -> bool {
        let Some(slot) = self.busy.iter_mut().find(|slot| **slot == Some(seq)) else {
            return false;
        };
        *slot = None;
        true
    }
}

pub(crate) struct Projection {
    pub(crate) identity: String,
    pub(crate) token: u32,
    environment: ICoreWebView2Environment12,
    web: ICoreWebView2_17,
    maps: [Option<Mapping>; 2],
    slots: Slots,
}

impl Projection {
    pub(crate) fn new(view: &WebView, identity: String, token: u32) -> Option<Self> {
        let web: ICoreWebView2_17 = view.webview().cast().ok()?;
        let environment = view.environment().cast().ok()?;
        let ready = HSTRING::from(format!(r#"{{"type":"roomReady","token":{token}}}"#));
        unsafe {
            web.PostWebMessageAsJson(&ready).ok()?;
        }
        Some(Self {
            identity,
            token,
            environment,
            web,
            maps: [None, None],
            slots: Slots::default(),
        })
    }

    pub(crate) fn fallback(view: &WebView, token: u32) {
        let failed = HSTRING::from(format!(r#"{{"type":"roomFallback","token":{token}}}"#));
        unsafe {
            let _ = view.webview().PostWebMessageAsJson(&failed);
        }
    }

    pub(crate) fn ack(&mut self, token: u32, seq: u32) -> bool {
        token == self.token && self.slots.release(seq)
    }

    /// A busy renderer skips superseded images. We never queue frame data
    /// on the voice engine or wait for a browser callback.
    pub(crate) fn present(&mut self, id: u64, w: u32, h: u32, bt709: bool, planes: [(&[u8], u32); 3]) -> Option<()> {
        let Some((index, seq)) = self.slots.take(id) else {
            return Some(());
        };
        let len = i420::size(w, h)?;
        if len > 3840 * 2160 * 3 / 2 {
            return None;
        }
        let map = &mut self.maps[index];
        let fresh = map.as_ref().is_none_or(|m| m.len != len);
        if fresh {
            let buffer = unsafe { self.environment.CreateSharedBuffer(len as u64).ok()? };
            *map = Some(Mapping { buffer, len });
        }
        let buffer = &map.as_ref()?.buffer;
        let info = HSTRING::from(format!(
            r#"{{"type":"roomFrame","token":{},"slot":{index},"seq":{seq},"width":{w},"height":{h},"bt709":{bt709}}}"#,
            self.token
        ));
        // SAFETY: the mapping has exactly len bytes and stays alive on this
        // thread. There is one writer, and a busy slot cannot be taken until
        // the page has finished reading. JS receives read-only access.
        unsafe {
            let mut ptr = std::ptr::null_mut();
            buffer.Buffer(&mut ptr).ok()?;
            if ptr.is_null() {
                return None;
            }
            i420::pack_into(w, h, planes, std::slice::from_raw_parts_mut(ptr, len))?;
            if fresh {
                self.web
                    .PostSharedBufferToScript(buffer, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY, &info)
                    .ok()?;
            } else {
                self.web.PostWebMessageAsJson(&info).ok()?;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slow_renderer_keeps_only_the_latest_frame_and_rejects_late_releases() {
        let mut slots = Slots::default();
        assert_eq!(slots.take(1), Some((0, 1)));
        assert_eq!(slots.take(1), None);
        assert_eq!(slots.take(2), Some((1, 2)));
        for id in 3..250 {
            assert_eq!(slots.take(id), None);
        }
        assert!(!slots.release(15));
        assert!(slots.release(2));
        assert_eq!(slots.take(250), Some((1, 3)));
        assert!(!slots.release(2));
        assert!(slots.release(1));
        assert_eq!(slots.take(250), None);
        assert_eq!(slots.take(251), Some((0, 4)));
    }
}
