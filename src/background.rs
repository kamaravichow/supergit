//! A single result computed on a worker thread and picked up by the UI later.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

pub struct Task<T> {
    receiver: Option<Receiver<T>>,
}

impl<T> Default for Task<T> {
    fn default() -> Self {
        Self { receiver: None }
    }
}

impl<T: Send + 'static> Task<T> {
    /// Runs `work` on a new thread. A task already running is abandoned: its
    /// result is dropped when it arrives.
    pub fn spawn(&mut self, work: impl FnOnce() -> T + Send + 'static) {
        let (sender, receiver) = channel();
        thread::spawn(move || {
            let _ = sender.send(work());
        });
        self.receiver = Some(receiver);
    }

    pub fn is_running(&self) -> bool {
        self.receiver.is_some()
    }

    /// Returns the result once it is ready.
    pub fn poll(&mut self) -> Option<T> {
        let receiver = self.receiver.as_ref()?;
        match receiver.try_recv() {
            Ok(value) => {
                self.receiver = None;
                Some(value)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                None
            }
        }
    }
}
