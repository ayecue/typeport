use std::cell::Cell;

// A preconnection message has already left the queue. A nested codec write
// must not overtake it or consume its capacity before the frame commits.
pub(crate) struct FramePermit<'a>(&'a Cell<bool>);

impl<'a> FramePermit<'a> {
    pub(super) fn new(transcoding: &'a Cell<bool>) -> Self {
        debug_assert!(!transcoding.get());
        transcoding.set(true);

        Self(transcoding)
    }
}

impl Drop for FramePermit<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
