#[cfg(not(target_has_atomic = "64"))]
use std::sync::Mutex;
#[cfg(target_has_atomic = "64")]
use std::sync::atomic::{AtomicU64, Ordering};

use super::status::DeliveryError;

/// Bindings and frames of every store share one sequence: a stale handle is never valid in another store.
static IDS: IdAllocator = IdAllocator::new(1);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BindingId(u64);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FrameId(u64);

impl BindingId {
    pub fn allocate() -> Result<Self, DeliveryError> {
        IDS.allocate().map(Self)
    }
}

impl FrameId {
    pub fn allocate() -> Result<Self, DeliveryError> {
        IDS.allocate().map(Self)
    }
}

struct IdAllocator {
    #[cfg(target_has_atomic = "64")]
    next: AtomicU64,
    #[cfg(not(target_has_atomic = "64"))]
    next: Mutex<u64>,
}

#[cfg(target_has_atomic = "64")]
impl IdAllocator {
    const fn new(first: u64) -> Self {
        Self {
            next: AtomicU64::new(first),
        }
    }

    fn allocate(&self) -> Result<u64, DeliveryError> {
        let mut id = self.next.load(Ordering::Relaxed);

        loop {
            let next = id.checked_add(1).ok_or(DeliveryError::Overload)?;

            match self
                .next
                .compare_exchange_weak(id, next, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => return Ok(id),
                Err(current) => id = current,
            }
        }
    }
}

#[cfg(not(target_has_atomic = "64"))]
impl IdAllocator {
    const fn new(first: u64) -> Self {
        Self {
            next: Mutex::new(first),
        }
    }

    fn allocate(&self) -> Result<u64, DeliveryError> {
        let mut next = self.next.lock().unwrap();
        let id = *next;

        *next = id.checked_add(1).ok_or(DeliveryError::Overload)?;

        Ok(id)
    }
}

#[cfg(test)]
#[path = "tests/id.rs"]
mod tests;
