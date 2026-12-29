use std::time::Duration;

use super::Session;

impl Session {
    pub(crate) fn begin_post(&self) -> PostGuard<'_> {
        self.post_count.set(self.post_count.get() + 1);

        PostGuard(self)
    }

    pub(crate) fn begin_stream(&self) -> StreamGuard<'_> {
        self.streams.set(self.streams.get() + 1);

        StreamGuard(self)
    }

    pub(crate) fn note_request(&self) {
        self.is_active.set(true);
    }

    pub(crate) fn should_disconnect(&self, period: Duration, idle_timeout: Duration) -> bool {
        if self.is_active.replace(false) || self.streams.get() > 0 {
            self.idle_duration.set(Duration::ZERO);
        } else {
            self.idle_duration.set(self.idle_duration.get() + period);
        }

        self.ended.get()
            || self.backlog.borrow().is_overloaded()
            || self.idle_duration.get() > idle_timeout
    }
}

pub(crate) struct PostGuard<'c>(&'c Session);

impl Drop for PostGuard<'_> {
    fn drop(&mut self) {
        let client = self.0;

        client.post_count.set(client.post_count.get() - 1);
        client.batch_signal.notify_waiters();
    }
}

pub(crate) struct StreamGuard<'c>(&'c Session);

impl Drop for StreamGuard<'_> {
    fn drop(&mut self) {
        let client = self.0;

        client.streams.set(client.streams.get() - 1);
        client.note_request();
    }
}
