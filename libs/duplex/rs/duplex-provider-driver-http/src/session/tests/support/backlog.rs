use super::*;

pub const LIMIT: usize = 1024;

pub struct Fixture;

impl Fixture {
    pub fn collect_batches(retained: &Backlog, sequence: u64) -> Vec<(u64, Vec<u8>)> {
        let mut batches = Vec::new();

        retained.visit_records(sequence, |sequence, batch| {
            batches.push((sequence, batch.to_vec()));
        });

        batches
    }
}
