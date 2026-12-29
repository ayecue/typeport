use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

use typecast_core::{Envelope, StreamError};

use crate::{BufferPool, OutboundRecord, Record};

const FIRST_READ_BYTES: usize = 4 * 1024;
const MAX_READ_BYTES: usize = 64 * 1024;

pub struct RecordStream<S: Envelope> {
    buffer: Rc<[u8]>,
    start: usize,
    end: usize,
    read_size: usize,
    read_max_size: usize,
    max_record_bytes: usize,
    buffers: BufferPool,
    envelope: PhantomData<S>,
}

impl<S: Envelope> Default for RecordStream<S> {
    fn default() -> Self {
        Self {
            buffer: Rc::from([]),
            start: 0,
            end: 0,
            read_size: FIRST_READ_BYTES,
            read_max_size: 0,
            max_record_bytes: Self::DEFAULT_MAX_RECORD_BYTES,
            buffers: BufferPool::default(),
            envelope: PhantomData,
        }
    }
}

impl<S: Envelope> fmt::Debug for RecordStream<S> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RecordStream")
            .field("unread", &self.unread_bytes())
            .finish_non_exhaustive()
    }
}

impl<S: Envelope> RecordStream<S> {
    pub const DEFAULT_MAX_RECORD_BYTES: usize = 64 * 1024 * 1024;
    pub const RESERVED_HEADER_BYTES: usize = S::MAX_HEADER_BYTES;

    #[must_use]
    pub fn with_max_record_bytes(mut self, max_record_bytes: usize) -> Self {
        self.max_record_bytes = max_record_bytes.min(S::MAX_RECORD_BYTES);

        self
    }

    pub fn enclose(record: &mut OutboundRecord) {
        record.prepend(S::create_header(record.len()).as_ref());
        record.append(S::FOOTER);
    }

    /// The bytes read that no complete record has consumed.
    #[must_use]
    pub fn unread_bytes(&self) -> usize {
        self.end - self.start
    }

    /// Pass the count of bytes read into it to [`Self::read`].
    pub fn prepare_read_target(&mut self) -> &mut [u8] {
        let size = self.read_size.max(self.resolve_incomplete_size());
        let fits = self.start + size <= self.buffer.len() && self.end < self.buffer.len();

        if !fits || Rc::get_mut(&mut self.buffer).is_none() {
            self.relocate(size);
        }

        let end = self.end;
        let read_target = &mut Rc::get_mut(&mut self.buffer)
            .expect("the stream reads into a buffer of its own")[end..];

        self.read_max_size = read_target.len();

        read_target
    }

    /// Reads the `count` bytes written into [`Self::prepare_read_target`]; an error resets the stream.
    pub fn read(
        &mut self,
        count: usize,
        mut receive: impl FnMut(Record),
    ) -> Result<(), StreamError> {
        self.read_while(count, |record| {
            receive(record);

            true
        })
        .map(|_| ())
    }

    /// Returns `false` when `receive` pauses delivery. Resume with `read_while(0, ...)`
    /// before preparing another read.
    pub fn read_while(
        &mut self,
        count: usize,
        mut receive: impl FnMut(Record) -> bool,
    ) -> Result<bool, StreamError> {
        let mut previous_len = if count == 0 { 0 } else { self.end - self.start };

        self.end += count;
        if count >= self.read_max_size && self.read_size < MAX_READ_BYTES {
            self.read_size *= 2;
        }

        loop {
            let remainder = &self.buffer[self.start..self.end];
            let span =
                S::resume_record(remainder, self.max_record_bytes, previous_len).and_then(|span| {
                    if span.is_none()
                        && remainder.len()
                            > self.max_record_bytes.saturating_add(S::MAX_HEADER_BYTES)
                    {
                        return Err(StreamError::RecordSize {
                            length: remainder.len(),
                            maximum: self.max_record_bytes,
                        });
                    }

                    Ok(span)
                });
            let span = match span {
                Ok(Some(span)) => span,
                Ok(None) => return Ok(true),
                Err(error) => {
                    self.start = 0;
                    self.end = 0;

                    return Err(error);
                }
            };

            let should_continue = receive(Record::new(
                Rc::clone(&self.buffer),
                self.start + span.start..self.start + span.end,
            ));

            self.start += span.next;
            if !should_continue {
                return Ok(false);
            }

            previous_len = 0;
        }
    }

    pub fn process(
        &mut self,
        mut bytes: &[u8],
        mut receive: impl FnMut(Record),
    ) -> Result<(), StreamError> {
        while !bytes.is_empty() {
            let read_target = self.prepare_read_target();
            let count = read_target.len().min(bytes.len());

            read_target[..count].copy_from_slice(&bytes[..count]);
            bytes = &bytes[count..];
            self.read(count, &mut receive)?;
        }

        Ok(())
    }

    /// `record` contains complete framed records; an incomplete one fails.
    pub fn split(
        record: &Record,
        max_record_bytes: usize,
        mut receive: impl FnMut(Record),
    ) -> Result<(), StreamError> {
        let range = record.range();
        let bytes = record.as_slice();
        let mut offset = 0;

        while offset < bytes.len() {
            let Some(span) = S::find_record(&bytes[offset..], max_record_bytes)? else {
                return Err(StreamError::Incomplete);
            };
            let start = range.start + offset;

            receive(Record::new(
                Rc::clone(record.buffer()),
                start + span.start..start + span.end,
            ));
            offset += span.next;
        }

        Ok(())
    }

    fn resolve_incomplete_size(&self) -> usize {
        let unread = self.unread_bytes();
        let size = S::resolve_record_size(&self.buffer[self.start..self.end]).unwrap_or(0);

        // Continue growing with received input until at least half of a large record has arrived.
        if size > MAX_READ_BYTES.max(unread.saturating_mul(2)) {
            return 0;
        }

        size
    }

    fn relocate(&mut self, size: usize) {
        let remainder_len = self.end - self.start;
        // An unknown length can outgrow the largest normal read. Reserve capacity for the delimiter
        // (or the first excess byte) even when the record exactly fills its limit.
        let size = if remainder_len >= size {
            let limit = self
                .max_record_bytes
                .saturating_add(S::MAX_HEADER_BYTES)
                .saturating_add(1);

            remainder_len.saturating_mul(2).min(limit)
        } else {
            size
        };

        if self.buffer.len() >= size
            && let Some(buffer) = Rc::get_mut(&mut self.buffer)
        {
            buffer.copy_within(self.start..self.end, 0);
        } else {
            let mut recycled_buffer = self.buffers.recycle_by_size(size);

            Rc::get_mut(&mut recycled_buffer).expect("a buffer nothing else references")
                [..remainder_len]
                .copy_from_slice(&self.buffer[self.start..self.end]);

            let previous_buffer = std::mem::replace(&mut self.buffer, recycled_buffer);

            self.buffers.retain(previous_buffer);
        }

        self.start = 0;
        self.end = remainder_len;
    }
}
