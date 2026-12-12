use std::collections::VecDeque;

use typecast_binary::Varuint;

const COMPACT_BYTES: usize = 64 * 1024;

pub(crate) struct Backlog {
    records: Vec<u8>,
    record_queue: VecDeque<Record>,
    first_sequence: u64,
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
            first_sequence: 1,
            limit,
            is_overloaded: false,
        }
    }

    pub(crate) fn push(&mut self, batch: &[u8]) -> bool {
        let sequence = self.last_sequence() + 1;
        let length = Varuint::measure(sequence) + batch.len();
        let start = self.records.len();
        let footprint = start - self.head() + Varuint::measure(length as u64) + length;

        if self.is_overloaded || footprint > self.limit {
            self.is_overloaded = true;

            return false;
        }

        self.records
            .extend_from_slice(Varuint::new(length as u64).as_bytes());
        self.records
            .extend_from_slice(Varuint::new(sequence).as_bytes());
        self.record_queue.push_back(Record {
            start,
            batch_start: self.records.len(),
        });
        self.records.extend_from_slice(batch);

        true
    }

    pub(crate) fn acknowledge(&mut self, sequence: u64) {
        while self.first_sequence <= sequence && self.record_queue.pop_front().is_some() {
            self.first_sequence += 1;
        }

        if self.record_queue.is_empty() {
            self.records.clear();
        } else if self.head() >= COMPACT_BYTES && self.head() * 2 >= self.records.len() {
            let trim_len = self.head();

            self.records.drain(..trim_len);
            for record in &mut self.record_queue {
                record.start -= trim_len;
                record.batch_start -= trim_len;
            }
        }
    }

    pub(crate) fn last_sequence(&self) -> u64 {
        self.first_sequence + self.record_queue.len() as u64 - 1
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
                self.first_sequence + offset as u64,
                &self.records[record.batch_start..end],
            );
        }

        Some(self.last_sequence())
    }

    fn find_index(&self, sequence: u64) -> Option<usize> {
        if !self.has_pending_records(sequence) {
            return None;
        }

        Some(
            usize::try_from(sequence.saturating_sub(self.first_sequence - 1)).unwrap_or(usize::MAX),
        )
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
