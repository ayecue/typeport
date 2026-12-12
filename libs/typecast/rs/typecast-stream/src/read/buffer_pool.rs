use std::rc::Rc;

use crate::Record;

const SMALLEST_BUFFER_BYTES: usize = 4 * 1024;
const MAX_STORED_BUFFER_BYTES: usize = 64 * 1024;
const MAX_STORED_BUFFERS: usize = 2;

/// Reuses buffers once no record references them.
#[derive(Default)]
pub struct BufferPool {
    buffer_storage: Vec<Rc<[u8]>>,
}

impl std::fmt::Debug for BufferPool {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BufferPool")
            .field("retained", &self.buffer_storage.len())
            .finish()
    }
}

impl BufferPool {
    pub fn create_record(&mut self, length: usize, fill: impl FnOnce(&mut [u8])) -> Record {
        let mut buffer = self.recycle_by_size(length);

        fill(&mut Rc::get_mut(&mut buffer).expect("a buffer nothing else references")[..length]);

        let record = Record::new(Rc::clone(&buffer), 0..length);

        self.retain(buffer);

        record
    }

    pub fn copy(&mut self, bytes: &[u8]) -> Record {
        self.create_record(bytes.len(), |record| record.copy_from_slice(bytes))
    }

    pub(crate) fn recycle_by_size(&mut self, size: usize) -> Rc<[u8]> {
        if size > MAX_STORED_BUFFER_BYTES {
            return Self::allocate_buffer(size);
        }

        if let Some(index) = self
            .buffer_storage
            .iter_mut()
            .position(|buffer| buffer.len() >= size && Rc::get_mut(buffer).is_some())
        {
            return self.buffer_storage.swap_remove(index);
        }

        if let Some(index) = self
            .buffer_storage
            .iter_mut()
            .position(|buffer| Rc::get_mut(buffer).is_some())
        {
            self.buffer_storage.swap_remove(index);
        }

        Self::allocate_buffer(size.next_power_of_two().max(SMALLEST_BUFFER_BYTES))
    }

    fn allocate_buffer(size: usize) -> Rc<[u8]> {
        std::iter::repeat_n(0, size).collect()
    }

    pub(crate) fn retain(&mut self, buffer: Rc<[u8]>) {
        if buffer.len() <= MAX_STORED_BUFFER_BYTES && self.buffer_storage.len() < MAX_STORED_BUFFERS
        {
            self.buffer_storage.push(buffer);
        }
    }
}
