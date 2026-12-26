use std::collections::VecDeque;
use std::time::Duration;

use duplex_strategy::{
    Admission, BindingId, Delivery, DeliveryError, FrameId, Offer, Selection, Strategy,
};

#[derive(Default)]
pub struct Sequence {
    frames: VecDeque<(FrameId, Duration)>,
    deadline: Option<Duration>,
}

impl Strategy for Sequence {
    type Options = ();
    type Stats = usize;

    fn stats(&self) -> usize {
        self.frames.len()
    }

    fn bind(&mut self, _: BindingId, (): ()) -> Result<usize, DeliveryError> {
        Ok(80)
    }
}

impl Delivery for Sequence {
    fn offer(&mut self, offer: Offer, capacity: &mut dyn Admission) -> Result<(), DeliveryError> {
        self.frames.push_back((capacity.store(None)?, offer.now));
        self.deadline = Some(offer.now);

        Ok(())
    }

    fn is_ready(&self) -> bool {
        self.frames.len() > 1 || (!self.frames.is_empty() && self.deadline.is_none())
    }

    fn deadline(&self) -> Option<Duration> {
        self.deadline
    }

    fn advance(&mut self, _: Duration, _: &mut dyn FnMut(FrameId)) {
        self.deadline = None;
    }

    fn select(&mut self, include: &mut dyn FnMut(FrameId) -> Selection) {
        if let Some(&(id, _)) = self.frames.front()
            && include(id) == Selection::Accepted
        {
            self.frames.pop_front();
            self.deadline = self.frames.front().map(|&(_, now)| now);
        }
    }

    fn invalidate(&mut self, _: BindingId, _: u32) -> Option<FrameId> {
        None
    }

    fn flush(&mut self, _: BindingId) {}

    fn release(&mut self, _: BindingId) {
        self.frames.clear();
        self.deadline = None;
    }
}
