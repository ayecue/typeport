use typecast_binary::BinaryWriter;

use crate::definition::{ErrorCode, FrameKind, Role};
use crate::frame::{BatchReader, FrameEncoder, FrameReader, Route, SliceKey};
use crate::output::ordered::{NextBatch, OrderedPass, OrderedStorage};
use crate::{Bundle, Error};

pub const ROUTE: Route = Route {
    from: Role::Client,
    channel: 1,
    connection: None,
};

pub const OTHER: Route = Route {
    from: Role::Client,
    channel: 2,
    connection: None,
};

pub const ANY_SIZE: usize = usize::MAX;
pub const FRAGMENT: u8 = FrameKind::Fragment as u8;

#[derive(Default)]
pub struct BatchFixture {
    storage: OrderedStorage,
    pass: OrderedPass,
}

impl BatchFixture {
    pub fn with_strategy(factory: &dyn crate::OrderedStrategyFactory) -> Self {
        Self {
            storage: OrderedStorage::default(),
            pass: OrderedPass::from_factory(Some(factory)),
        }
    }

    pub fn storage(&self) -> &OrderedStorage {
        &self.storage
    }

    pub fn set_capacity(&mut self, available: usize) {
        self.pass.set_capacity(Some(crate::RecordCapacity {
            available,
            limit: usize::MAX,
        }));
    }

    pub fn unsent_len(&self) -> usize {
        self.storage
            .outboxes()
            .iter()
            .map(|outbox| outbox.frames().len() - outbox.unsent_start())
            .sum()
    }

    pub fn write(&mut self, route: Route, bundle: Bundle, payload: &[u8]) {
        self.try_write(route, bundle, ANY_SIZE, 0, |frames| {
            frames.write_raw(0, payload)
        })
        .expect("the write fits the transport's buffer");
    }

    pub fn try_write(
        &mut self,
        route: Route,
        bundle: Bundle,
        max_frame: usize,
        queued_bytes: usize,
        write: impl FnOnce(&mut FrameEncoder<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if !self.storage.has_capacity(queued_bytes) {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        self.storage
            .encode(route, bundle, 0, max_frame, write)
            .map(|_| ())
    }

    pub fn take_one(&mut self, batch: &mut BinaryWriter) -> bool {
        self.pass.begin(&mut self.storage);

        let next = self.pass.take_next(&mut self.storage, batch);

        if let NextBatch::Ready { start } = next {
            batch.remove_front(start);
        }

        OrderedPass::end(&mut self.storage);

        matches!(next, NextBatch::Ready { .. })
    }

    pub fn expect_capacity_wait(&mut self) {
        let mut batch = BinaryWriter::new();

        self.pass.begin(&mut self.storage);

        let mut result = self.pass.take_next(&mut self.storage, &mut batch);

        if matches!(result, NextBatch::Complete) {
            // A fragment can end the previous pass before the next bundle is eligible.
            OrderedPass::end(&mut self.storage);
            self.pass.begin(&mut self.storage);
            result = self.pass.take_next(&mut self.storage, &mut batch);
        }

        OrderedPass::end(&mut self.storage);
        assert!(matches!(result, NextBatch::WaitForCapacity));
    }

    pub fn take_batches(&mut self) -> Vec<Vec<u8>> {
        let mut batches = Vec::new();

        while !self.storage.is_empty() {
            batches.extend(self.flush_batches());
        }

        batches
    }

    pub fn flush_batches(&mut self) -> Vec<Vec<u8>> {
        let mut batch = BinaryWriter::new();
        let mut batches = Vec::new();

        self.pass.begin(&mut self.storage);
        loop {
            let start = match self.pass.take_next(&mut self.storage, &mut batch) {
                NextBatch::Ready { start } => start,
                NextBatch::Failure => panic!("the batch is written"),
                NextBatch::WaitForCapacity => panic!("the batch fits"),
                NextBatch::Complete => break,
            };

            batches.push(batch.as_slice()[start..].to_vec());
        }

        OrderedPass::end(&mut self.storage);

        batches
    }

    pub fn collect_payloads(batches: &[Vec<u8>], channel: u32) -> Vec<Vec<u8>> {
        let mut payloads = Vec::new();
        let mut fragments = Vec::new();
        let mut aliases = std::collections::HashMap::new();

        for batch in batches {
            for slice in BatchReader::new(batch).expect("the batch reads") {
                let slice = slice.expect("the slice reads");
                let route = match slice.key {
                    SliceKey::NoAlias(route) => route,
                    SliceKey::Announcement(alias, route) => {
                        aliases.insert(alias, route);

                        route
                    }
                    SliceKey::Alias(alias) => aliases[&alias],
                };

                if route.channel != channel {
                    continue;
                }

                let mut reader = FrameReader::new(batch, slice.frames);

                while let Some(raw) = reader.read_raw().expect("the frames read") {
                    let payload = &batch[raw.payload];

                    if raw.kind != FRAGMENT {
                        payloads.push(payload.to_vec());
                        continue;
                    }

                    fragments.extend_from_slice(&payload[1..]);
                    if payload[0] == 1 {
                        let mut frame = FrameReader::new(&fragments, 0..fragments.len());
                        let raw = frame
                            .read_raw()
                            .expect("the frame reads")
                            .expect("a frame was written");

                        payloads.push(fragments[raw.payload].to_vec());
                        fragments.clear();
                    }
                }
            }
        }

        payloads
    }

    pub fn collect_frames(batches: &[Vec<u8>], channel: u32) -> Vec<(u8, Vec<u8>)> {
        let mut frames = Vec::new();

        for batch in batches {
            for slice in BatchReader::new(batch).expect("the batch reads") {
                let slice = slice.expect("the slice reads");
                let SliceKey::NoAlias(route) = slice.key else {
                    continue;
                };

                if route.channel != channel {
                    continue;
                }

                let mut reader = FrameReader::new(batch, slice.frames);

                while let Some(raw) = reader.read_raw().expect("the frames read") {
                    frames.push((raw.kind, batch[raw.payload].to_vec()));
                }
            }
        }

        frames
    }
}
