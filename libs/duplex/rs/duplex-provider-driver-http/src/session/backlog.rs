use std::collections::VecDeque;

use duplex_transport::RecordCapacity;
use duplex_transport_http::Records;

const COMPACT_BYTES: usize = 64 * 1024;

pub(crate) struct Backlog {
    records: Vec<u8>,
    record_queue: VecDeque<Record>,
    acknowledged: u64,
    last_handoff: u64,
    limit: usize,
    is_overloaded: bool,
}

#[derive(Clone, Copy)]
struct Record {
    start: usize,
    batch_start: usize,
}

impl Backlog {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            records: Vec::new(),
            record_queue: VecDeque::new(),
            acknowledged: 0,
            last_handoff: 0,
            limit,
            is_overloaded: false,
        }
    }

    pub(crate) fn push(&mut self, batch: &[u8]) -> bool {
        if self.is_overloaded {
            return false;
        }

        let Some(sequence) = self.last_sequence().checked_add(1) else {
            self.is_overloaded = true;

            return false;
        };

        if self.head() != 0 && self.limit - self.records.len() < batch.len() + Records::MAX_PREFIX {
            self.compact();
        }

        let start = self.records.len();
        let available = self.limit - (start - self.head());
        let Ok(batch_start) = Records::append(&mut self.records, sequence, batch, available) else {
            self.is_overloaded = true;

            return false;
        };

        self.record_queue.push_back(Record { start, batch_start });

        true
    }

    pub(crate) fn capacity(&self) -> Option<RecordCapacity> {
        let next = self.last_sequence().checked_add(1)?;
        let retained = self.records.len() - self.head();

        Some(RecordCapacity {
            available: Records::batch_capacity(next, self.limit - retained),
            limit: Records::batch_capacity(next, self.limit),
        })
    }

    pub(crate) fn acknowledge(&mut self, sequence: u64) -> bool {
        let previous = self.acknowledged;

        while self.acknowledged < sequence && self.record_queue.pop_front().is_some() {
            self.acknowledged += 1;
        }

        if self.record_queue.is_empty() {
            self.records.clear();
        } else if self.head() >= COMPACT_BYTES && self.head() * 2 >= self.records.len() {
            self.compact();
        }

        self.acknowledged > previous
    }

    pub(crate) fn has_retained_records(&self) -> bool {
        !self.record_queue.is_empty()
    }

    pub(crate) fn needs_acknowledgement(&self, sequence: u64) -> bool {
        self.acknowledged < sequence
    }

    fn compact(&mut self) {
        let trim_len = self.head();

        self.records.drain(..trim_len);
        for record in &mut self.record_queue {
            record.start -= trim_len;
            record.batch_start -= trim_len;
        }
    }

    pub(crate) fn last_sequence(&self) -> u64 {
        self.acknowledged + self.record_queue.len() as u64
    }

    pub(crate) fn outstanding_bytes(&self) -> usize {
        self.collect_records(self.last_handoff)
            .map_or(0, |(records, _)| records.len())
    }

    pub(crate) fn record_handoff(&mut self, sequence: u64) -> bool {
        let sequence = sequence.min(self.last_sequence());

        if sequence <= self.last_handoff {
            return false;
        }

        self.last_handoff = sequence;

        true
    }

    pub(crate) fn has_pending_records(&self, sequence: u64) -> bool {
        self.last_sequence() > sequence
    }

    pub(crate) fn is_overloaded(&self) -> bool {
        self.is_overloaded
    }

    pub(crate) fn collect_records(&self, sequence: u64) -> Option<(&[u8], u64)> {
        let index = self.find_index(sequence)?;

        Some((
            &self.records[self.record_queue[index].start..],
            self.last_sequence(),
        ))
    }

    pub(crate) fn visit_records(
        &self,
        sequence: u64,
        mut visit_record: impl FnMut(u64, &[u8]),
    ) -> Option<u64> {
        let index = self.find_index(sequence)?;

        for (offset, record) in self.record_queue.iter().enumerate().skip(index) {
            let end = self
                .record_queue
                .get(offset + 1)
                .map_or(self.records.len(), |next| next.start);

            visit_record(
                self.acknowledged + offset as u64 + 1,
                &self.records[record.batch_start..end],
            );
        }

        Some(self.last_sequence())
    }

    fn find_index(&self, sequence: u64) -> Option<usize> {
        if self.record_queue.is_empty() || !self.has_pending_records(sequence) {
            return None;
        }

        Some(usize::try_from(sequence.saturating_sub(self.acknowledged)).unwrap_or(usize::MAX))
    }

    fn head(&self) -> usize {
        self.record_queue
            .front()
            .map_or(self.records.len(), |record| record.start)
    }
}

#[cfg(test)]
#[path = "tests/backlog.rs"]
mod tests;
