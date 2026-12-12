use std::cell::RefCell;
use std::fmt;
use std::rc::{Rc, Weak};

const MAX_STORED_BUFFERS: usize = 16;

/// The prefix reserves envelope or transport framing bytes; dropping the record returns its buffer to the pool.
pub struct OutboundRecord {
    bytes: Vec<u8>,
    start: usize,
    pool: Weak<OutboundPool>,
}

impl OutboundRecord {
    pub fn new(bytes: Vec<u8>, start: usize, pool: &Rc<OutboundPool>) -> Self {
        Self {
            bytes,
            start,
            pool: Rc::downgrade(pool),
        }
    }

    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[self.start..]
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len() - self.start
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn prepend(&mut self, header: &[u8]) {
        if header.len() <= self.start {
            self.start -= header.len();
            self.bytes[self.start..self.start + header.len()].copy_from_slice(header);
        } else {
            self.bytes.splice(..self.start, header.iter().copied());
            self.start = 0;
        }
    }

    pub fn append(&mut self, footer: &[u8]) {
        self.bytes.extend_from_slice(footer);
    }

    #[must_use]
    /// Without the reserved prefix; the buffer does not return to its pool.
    pub fn into_vec(mut self) -> Vec<u8> {
        let mut bytes = std::mem::take(&mut self.bytes);

        bytes.drain(..self.start);

        bytes
    }
}

impl From<Vec<u8>> for OutboundRecord {
    fn from(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            start: 0,
            pool: Weak::new(),
        }
    }
}

impl From<&[u8]> for OutboundRecord {
    fn from(bytes: &[u8]) -> Self {
        Self::from(bytes.to_vec())
    }
}

impl AsRef<[u8]> for OutboundRecord {
    fn as_ref(&self) -> &[u8] {
        self.as_slice()
    }
}

impl fmt::Debug for OutboundRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("OutboundRecord")
            .field(&self.as_slice())
            .finish()
    }
}

impl Drop for OutboundRecord {
    fn drop(&mut self) {
        if let Some(pool) = self.pool.upgrade() {
            pool.release(std::mem::take(&mut self.bytes));
        }
    }
}

#[derive(Default)]
pub struct OutboundPool(RefCell<Vec<Vec<u8>>>);

impl OutboundPool {
    pub fn take(&self, capacity: usize) -> Vec<u8> {
        self.0
            .borrow_mut()
            .pop()
            .unwrap_or_else(|| Vec::with_capacity(capacity))
    }

    pub fn release(&self, mut bytes: Vec<u8>) {
        let mut buffer_storage = self.0.borrow_mut();

        if buffer_storage.len() < MAX_STORED_BUFFERS && bytes.capacity() > 0 {
            bytes.clear();
            buffer_storage.push(bytes);
        }
    }
}
