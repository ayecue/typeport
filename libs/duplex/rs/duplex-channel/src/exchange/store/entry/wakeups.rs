use std::task::Waker;

#[derive(Default)]
pub(in crate::exchange::store) struct EntryWakerSet {
    pub(super) input: Option<Waker>,
    pub(super) output: Option<Waker>,
    pub(super) outcome: Option<Waker>,
}

impl EntryWakerSet {
    pub(in crate::exchange::store) fn wake(self) {
        if let Some(waker) = self.input {
            waker.wake();
        }

        if let Some(waker) = self.output {
            waker.wake();
        }

        if let Some(waker) = self.outcome {
            waker.wake();
        }
    }

    pub(in crate::exchange::store) fn extend_into(self, wakers: &mut Vec<Waker>) {
        if let Some(waker) = self.input {
            wakers.push(waker);
        }

        if let Some(waker) = self.output {
            wakers.push(waker);
        }

        if let Some(waker) = self.outcome {
            wakers.push(waker);
        }
    }
}
