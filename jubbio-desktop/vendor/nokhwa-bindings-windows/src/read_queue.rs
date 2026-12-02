//! A single outstanding asynchronous read with cancellation and an absolute deadline.
use std::sync::{Condvar, Mutex};
use std::time::Instant;

pub(crate) struct ReadQueue<T> {
    state: Mutex<State<T>>,
    ready: Condvar,
}
struct State<T> {
    closed: bool,
    pending: bool,
    completed: Option<Result<Option<T>, String>>,
}
impl<T> ReadQueue<T> {
    pub(crate) fn new() -> Self {
        Self { state: Mutex::new(State { closed: false, pending: false, completed: None }), ready: Condvar::new() }
    }
    pub(crate) fn begin(&self) -> Result<(), String> {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if state.closed { return Err("Camera read cancelled".into()); }
        if state.pending { return Err("Camera read already pending".into()); }
        state.pending = true;
        state.completed = None;
        Ok(())
    }
    pub(crate) fn complete(&self, result: Result<Option<T>, String>) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if state.closed || !state.pending { return; }
        state.pending = false;
        state.completed = Some(result);
        self.ready.notify_all();
    }
    pub(crate) fn cancel(&self) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.closed = true;
        state.pending = false;
        state.completed = None;
        self.ready.notify_all();
    }
    pub(crate) fn wait(&self, deadline: Instant) -> Result<Option<T>, String> {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if state.closed { return Err("Camera read cancelled".into()); }
            if let Some(result) = state.completed.take() { return result; }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                state.closed = true;
                state.pending = false;
                return Err("Camera delivered no frame before the read deadline".into());
            }
            state = self.ready.wait_timeout(state, remaining).unwrap_or_else(|p| p.into_inner()).0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    #[test]
    fn cancellation_wakes_a_read_that_never_receives_a_frame() {
        for _ in 0..24 {
            let queue = Arc::new(ReadQueue::<()>::new());
            let lifetime = Arc::downgrade(&queue);
            queue.begin().unwrap();
            let reader = queue.clone();
            let (finished, result) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                finished.send(reader.wait(Instant::now() + Duration::from_secs(30))).unwrap();
            });
            queue.cancel();
            assert!(result.recv_timeout(Duration::from_secs(1)).unwrap().is_err());
            worker.join().unwrap();
            assert!(queue.begin().is_err());
            drop(queue);
            assert!(lifetime.upgrade().is_none());
        }
    }

    #[test]
    fn no_frame_deadline_closes_the_queue_and_rejects_late_callbacks() {
        let queue = ReadQueue::<u8>::new();
        queue.begin().unwrap();
        assert!(queue.wait(Instant::now() + Duration::from_millis(10)).is_err());
        queue.complete(Ok(Some(7)));
        assert!(queue.begin().is_err());
        assert!(queue.wait(Instant::now()).is_err());
    }

    #[test]
    fn ticks_errors_and_samples_complete_one_request_without_buffer_growth() {
        for _ in 0..24 {
            let queue = ReadQueue::new();
            for value in [Ok(None), Ok(Some(42)), Err("end of stream".into())] {
                queue.begin().unwrap();
                queue.complete(value.clone());
                queue.complete(Ok(Some(99))); // A duplicate callback cannot replace the result.
                assert_eq!(queue.wait(Instant::now()), value);
            }
            queue.cancel();
        }
    }
}
