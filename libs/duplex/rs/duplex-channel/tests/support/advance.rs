use std::collections::VecDeque;
use std::time::Duration;

use duplex_strategy::{
    BindingId, Delivery, DeliveryError, DeliverySubmission, FrameId, FrameStorage, Selection,
    Strategy,
};

pub struct AdvanceQueue {
    frames: VecDeque<FrameId>,
    ready: bool,
    advances: usize,
    deadline: Duration,
    pub selection_deadline: Duration,
    on_first_advance: Option<Box<dyn FnOnce()>>,
}

impl AdvanceQueue {
    pub fn new(callback: impl FnOnce() + 'static) -> Self {
        Self {
            frames: VecDeque::new(),
            ready: false,
            advances: 0,
            deadline: Duration::from_millis(10),
            selection_deadline: Duration::from_millis(10),
            on_first_advance: Some(Box::new(callback)),
        }
    }
}

impl Strategy for AdvanceQueue {
    type Options = ();
    type Stats = usize;

    fn stats(&self) -> usize {
        self.advances
    }

    fn bind(&mut self, _: BindingId, (): ()) -> Result<usize, DeliveryError> {
        Ok(80)
    }
}

impl Delivery for AdvanceQueue {
    fn submit(
        &mut self,
        _: DeliverySubmission,
        capacity: &mut dyn FrameStorage,
    ) -> Result<(), DeliveryError> {
        self.frames.push_back(capacity.store(None)?);

        Ok(())
    }

    fn deadline(&self) -> Option<Duration> {
        Some(self.deadline)
    }

    fn advance(&mut self, _: Duration, _: &mut dyn FnMut(FrameId)) {
        self.advances += 1;
        self.ready = !self.frames.is_empty();
        if let Some(callback) = self.on_first_advance.take() {
            callback();
        }
    }

    fn is_ready(&self) -> bool {
        self.ready
    }

    fn select(&mut self, include: &mut dyn FnMut(FrameId) -> Selection) {
        if self.ready && include(self.frames[0]) == Selection::Accepted {
            self.frames.pop_front();
            self.ready = false;
            self.deadline = self.selection_deadline;
        }
    }

    fn invalidate(&mut self, _: BindingId, _: u32) -> Option<FrameId> {
        None
    }

    fn flush(&mut self, _: BindingId) {}

    fn release(&mut self, _: BindingId) {
        self.frames.clear();
        self.ready = false;
    }
}
