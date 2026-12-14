use std::collections::VecDeque;
use std::io;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

use super::exit::Exit;

#[derive(Default)]
pub(crate) struct ProcessState {
    stderr_tail: Mutex<VecDeque<u8>>,
    exit: Mutex<Option<Result<Exit, Arc<io::Error>>>>,
    exit_signal: Notify,
    is_stderr_end: AtomicBool,
    stderr_end_signal: Notify,
}

impl ProcessState {
    pub(crate) fn append_stderr(&self, bytes: &[u8], tail: usize) {
        let mut stderr_tail = Self::lock(&self.stderr_tail);
        let skip = bytes.len().saturating_sub(tail);

        stderr_tail.extend(&bytes[skip..]);

        let excess = stderr_tail.len().saturating_sub(tail);

        stderr_tail.drain(..excess);
    }

    /// Starts at a UTF-8 character boundary.
    pub(crate) fn stderr_tail(&self) -> String {
        let stderr_tail = Self::lock(&self.stderr_tail);
        let bytes: Vec<u8> = stderr_tail
            .iter()
            .copied()
            .skip_while(|byte| byte & 0b1100_0000 == 0b1000_0000)
            .collect();

        String::from_utf8_lossy(&bytes).into_owned()
    }

    pub(crate) fn end_stderr(&self) {
        self.is_stderr_end.store(true, Ordering::Release);
        self.stderr_end_signal.notify_waiters();
    }

    pub(crate) async fn wait_stderr_end(&self) {
        loop {
            let mut signal = pin!(self.stderr_end_signal.notified());

            signal.as_mut().enable();
            if self.is_stderr_end.load(Ordering::Acquire) {
                return;
            }

            signal.await;
        }
    }

    pub(crate) fn set_exit(&self, exit: io::Result<Exit>) {
        *Self::lock(&self.exit) = Some(exit.map_err(Arc::new));
        self.exit_signal.notify_waiters();
    }

    pub(crate) fn exit(&self) -> Option<io::Result<Exit>> {
        Self::lock(&self.exit).as_ref().map(|exit| {
            exit.clone()
                .map_err(|error| io::Error::new(error.kind(), error.to_string()))
        })
    }

    pub(crate) async fn wait_exit(&self) -> io::Result<Exit> {
        loop {
            let mut signal = pin!(self.exit_signal.notified());

            signal.as_mut().enable();
            if let Some(exit) = self.exit() {
                return exit;
            }

            signal.await;
        }
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
