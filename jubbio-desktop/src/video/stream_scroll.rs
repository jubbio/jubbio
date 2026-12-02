//! Wakes the GPUI task only when a native stream frame receives wheel input; no polling timer.
use std::{
    future::Future,
    pin::Pin,
    sync::Mutex,
    task::{Context, Poll, Waker},
};

struct Bridge {
    delta: f32,
    waker: Option<Waker>,
}
static BRIDGE: Mutex<Bridge> = Mutex::new(Bridge {
    delta: 0.0,
    waker: None,
});

pub(super) fn push(delta: f32) {
    if !delta.is_finite() || delta == 0.0 {
        return;
    }
    let wake = {
        let mut bridge = BRIDGE.lock().unwrap_or_else(|p| p.into_inner());
        bridge.delta = (bridge.delta + delta.clamp(-10000.0, 10000.0)).clamp(-20000.0, 20000.0);
        bridge.waker.take()
    };
    if let Some(waker) = wake {
        waker.wake();
    }
}

pub(crate) fn clear() {
    BRIDGE.lock().unwrap_or_else(|p| p.into_inner()).delta = 0.0;
}

pub(crate) async fn next() -> f32 {
    Wheel.await
}
struct Wheel;
impl Future for Wheel {
    type Output = f32;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<f32> {
        let mut bridge = BRIDGE.lock().unwrap_or_else(|p| p.into_inner());
        if bridge.delta != 0.0 {
            bridge.waker = None;
            Poll::Ready(std::mem::take(&mut bridge.delta))
        } else {
            bridge.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    struct WakeCount(AtomicUsize);
    impl std::task::Wake for WakeCount {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }
    #[test]
    fn wheel_wakes_on_input_and_preserves_high_resolution_deltas() {
        clear();
        let count = Arc::new(WakeCount(AtomicUsize::new(0)));
        let waker = Waker::from(count.clone());
        let mut cx = Context::from_waker(&waker);
        let mut future = std::pin::pin!(Wheel);
        assert!(future.as_mut().poll(&mut cx).is_pending());
        push(f32::NAN);
        push(0.0);
        assert_eq!(count.0.load(Ordering::Relaxed), 0);
        push(12.5);
        push(3.25);
        assert_eq!(count.0.load(Ordering::Relaxed), 1);
        assert_eq!(future.as_mut().poll(&mut cx), Poll::Ready(15.75));
        push(-7.0);
        assert_eq!(future.as_mut().poll(&mut cx), Poll::Ready(-7.0));
        push(100.0);
        clear();
        assert!(future.as_mut().poll(&mut cx).is_pending());
    }
}
