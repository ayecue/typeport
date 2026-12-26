use std::time::Duration;

use super::id::{BindingId, FrameId};
use super::status::DeliveryError;

#[derive(Clone, Copy)]
pub struct Offer {
    pub binding: BindingId,
    pub key: u32,
    pub bytes: usize,
    pub now: Duration,
}

pub trait Admission {
    /// Replacing a frame requires the current handle for this binding and key.
    fn store(&mut self, previous: Option<FrameId>) -> Result<FrameId, DeliveryError>;
}
