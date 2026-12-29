use std::fmt::Write;

use typecast_binary::BinaryWriter;

use crate::Bundle;
use crate::frame::Route;
use crate::output::ordered::OrderedStorage;
use crate::output::ordered::test_support::{ANY_SIZE, BatchFixture, OTHER, ROUTE};

#[test]
fn should_match_batch_traces() {
    let path = std::path::Path::new(env!("TYPEPORT_TESTS")).join("duplex/fixtures/batches.json");
    let mut traces: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let update = std::env::var_os("UPDATE_FIXTURES").is_some();

    for (name, turns) in traces.as_object_mut().unwrap() {
        let mut fixture = BatchFixture::default();

        for (index, turn) in turns.as_array_mut().unwrap().iter_mut().enumerate() {
            for send in turn["sends"].as_array().unwrap() {
                let channel = serde_json::from_value(send["channel"].clone()).unwrap();
                let connection = serde_json::from_value(send["connection"].clone()).unwrap();
                let route = Route {
                    channel,
                    connection: duplex_core::ConnectionId::new(connection),
                    ..ROUTE
                };
                let bundle = send.get("bundle").map_or(Bundle::Common, |key| {
                    Bundle::Key(serde_json::from_value(key.clone()).unwrap())
                });
                let size = serde_json::from_value(send["size"].clone()).unwrap();

                fixture
                    .try_write(route, bundle, ANY_SIZE, 0, |encoder| {
                        encoder.write_message(channel, None, |writer| {
                            writer.write_raw(&vec![0; size]);

                            Ok(())
                        })
                    })
                    .unwrap();
            }

            let actual = fixture.flush_batches();

            if update {
                let encoded: Vec<serde_json::Value> = actual
                    .iter()
                    .map(|batch| {
                        let mut parts: Vec<serde_json::Value> = Vec::new();
                        let mut i = 0;

                        while i < batch.len() {
                            if batch[i] == 0 {
                                let start = i;

                                while i < batch.len() && batch[i] == 0 {
                                    i += 1;
                                }

                                if i - start >= 16 {
                                    parts.push(serde_json::Value::from(i - start));
                                    continue;
                                }

                                i = start;
                            }

                            let start = i;

                            while i < batch.len() {
                                if batch[i] == 0 {
                                    let z_start = i;

                                    while i < batch.len() && batch[i] == 0 {
                                        i += 1;
                                    }

                                    if i - z_start >= 16 {
                                        i = z_start;
                                        break;
                                    }
                                } else {
                                    i += 1;
                                }
                            }

                            let mut hex = String::with_capacity((i - start) * 2);

                            for b in &batch[start..i] {
                                let _ = write!(hex, "{b:02x}");
                            }

                            parts.push(serde_json::Value::String(hex));
                        }

                        serde_json::Value::Array(parts)
                    })
                    .collect();

                turn["batches"] = serde_json::Value::Array(encoded);
                continue;
            }

            let expected = turn["batches"].as_array().unwrap();

            assert_eq!(actual.len(), expected.len(), "{name} turn {index}");
            for (batch, parts) in actual.iter().zip(expected) {
                let mut bytes = Vec::new();

                for part in parts.as_array().unwrap() {
                    if let Some(hex) = part.as_str() {
                        for offset in (0..hex.len()).step_by(2) {
                            bytes.push(u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap());
                        }
                    } else {
                        let count: usize = serde_json::from_value(part.clone()).unwrap();

                        bytes.resize(bytes.len() + count, 0);
                    }
                }

                assert!(batch == &bytes, "{name} turn {index}");
            }
        }

        assert!(fixture.storage().is_empty(), "{name}");
    }

    if update {
        std::fs::write(&path, serde_json::to_string_pretty(&traces).unwrap() + "\n").unwrap();
    }
}

#[test]
fn should_preserve_the_planned_record_when_another_write_extends_the_bundle() {
    let [mut control, mut limited] = std::array::from_fn(|_| {
        let mut fixture = BatchFixture::default();

        fixture.write(ROUTE, Bundle::Common, &[1]);

        fixture
    });
    let mut expected = BinaryWriter::new();

    assert!(control.take_one(&mut expected));
    limited.set_capacity(expected.len() - 1);
    assert!(!limited.take_one(&mut BinaryWriter::new()));

    limited.write(ROUTE, Bundle::Common, &[2]);
    limited.set_capacity(expected.len());

    let mut actual = BinaryWriter::new();

    assert!(limited.take_one(&mut actual));
    assert_eq!(actual.as_slice(), expected.as_slice());
    assert_eq!(
        BatchFixture::collect_payloads(&limited.take_batches(), ROUTE.channel),
        [vec![2]]
    );
}

#[test]
fn should_resume_a_snapshot_before_giving_ordered_output_its_turn() {
    use crate::output::delivery::DeliverySelection;
    use crate::output::ordered::{NextBatch, OrderedPass};

    let mut storage = OrderedStorage::default();
    let mut pass = OrderedPass::default();
    let mut batch = BinaryWriter::new();
    let snapshot = DeliverySelection {
        route: ROUTE,
        bundle: Bundle::Common,
        frames: vec![Box::new([0, 1, 42])],
    };

    pass.set_capacity(Some(crate::RecordCapacity {
        available: 0,
        limit: 128,
    }));
    assert!(matches!(
        pass.commit_delivery(&mut storage, snapshot, &mut batch),
        NextBatch::WaitForCapacity
    ));
    OrderedPass::end(&mut storage);
    storage
        .encode(OTHER, Bundle::Common, 0, ANY_SIZE, |frames| {
            frames.write_raw(0, &[1])
        })
        .unwrap();
    assert!(!pass.can_select(&storage));

    pass.set_capacity(None);
    pass.begin(&mut storage);
    assert!(matches!(
        pass.take_next(&mut storage, &mut batch),
        NextBatch::Ready { .. }
    ));
    OrderedPass::end(&mut storage);
    assert!(!pass.can_select(&storage));

    pass.begin(&mut storage);
    assert!(matches!(
        pass.take_next(&mut storage, &mut batch),
        NextBatch::Ready { .. }
    ));
    OrderedPass::end(&mut storage);
    assert!(pass.can_select(&storage));
    assert!(storage.is_empty());
}

#[test]
fn should_preserve_aliases_fragments_and_bundle_order_until_a_record_fits() {
    let route = Route {
        connection: duplex_core::ConnectionId::new(1),
        ..ROUTE
    };

    for (size, shared) in [(12, false), (12, true), (150_000, false), (150_000, true)] {
        let [mut control, mut limited] = std::array::from_fn(|_| {
            let mut fixture = BatchFixture::default();

            fixture.write(route, Bundle::Common, &vec![1; size]);
            if shared {
                fixture.write(
                    Route {
                        channel: 2,
                        ..route
                    },
                    Bundle::Common,
                    &[2],
                );
            }

            fixture.write(route, Bundle::Key(2), &[3]);

            fixture
        });

        for expected in control.take_batches() {
            let pending = limited.storage().pending_bytes();

            limited.set_capacity(expected.len() - 1);
            limited.expect_capacity_wait();
            assert_eq!(limited.storage().pending_bytes(), pending);
            limited.set_capacity(expected.len());

            let mut actual = BinaryWriter::new();

            assert!(limited.take_one(&mut actual));
            assert_eq!(actual.as_slice(), expected);
        }

        assert!(limited.storage().is_empty());
    }
}

#[test]
fn should_send_one_batch_per_bundle_in_write_order() {
    let mut fixture = BatchFixture::default();

    for key in 1..=3u8 {
        fixture.write(ROUTE, Bundle::Key(key.into()), &[key]);
        fixture.write(OTHER, Bundle::Key(key.into()), &[10 + key]);
    }

    let batches = fixture.flush_batches();

    assert_eq!(batches.len(), 3);
    assert!(fixture.storage().is_empty());
    for (key, batch) in (1..=3u8).zip(&batches) {
        let batch = std::slice::from_ref(batch);

        assert_eq!(
            BatchFixture::collect_payloads(batch, ROUTE.channel),
            [[key]]
        );
        assert_eq!(
            BatchFixture::collect_payloads(batch, OTHER.channel),
            [[10 + key]]
        );
    }
}

#[test]
fn should_defer_later_bundles_until_the_fragmented_frame_finishes() {
    let mut fixture = BatchFixture::default();
    let large = vec![2; 150_000];

    fixture.write(ROUTE, Bundle::Key(1), &[1]);
    fixture.write(ROUTE, Bundle::Key(2), &large);
    fixture.write(ROUTE, Bundle::Key(3), &[3]);

    let mut batches = fixture.flush_batches();

    assert_eq!(batches.len(), 2);
    assert!(!fixture.storage().is_empty());
    batches.extend(fixture.take_batches());
    assert_eq!(
        BatchFixture::collect_payloads(&batches, ROUTE.channel),
        [vec![1], large, vec![3]]
    );
}

#[test]
fn should_defer_a_channel_after_a_bundle_change() {
    let mut fixture = BatchFixture::default();

    fixture.write(ROUTE, Bundle::Common, &[1]);
    fixture.write(ROUTE, Bundle::Key(1), &[2]);
    fixture.write(ROUTE, Bundle::Common, &[3]);

    let first = fixture.flush_batches();
    let second = fixture.flush_batches();

    assert_eq!(
        BatchFixture::collect_payloads(&first, ROUTE.channel),
        [[1], [2]]
    );
    assert_eq!(first.len(), 2);
    assert_eq!(
        BatchFixture::collect_payloads(&second, ROUTE.channel),
        [[3]]
    );
    assert!(fixture.storage().is_empty());
}

#[derive(Debug)]
struct FifoSingleFrameFactory {
    fragment_bytes: usize,
}

struct FifoSingleFrameStrategy {
    fragment_bytes: usize,
    ready: Vec<usize>,
    cursor: usize,
}

impl crate::OrderedStrategyFactory for FifoSingleFrameFactory {
    fn create(&self) -> Box<dyn crate::OrderedStrategy> {
        Box::new(FifoSingleFrameStrategy {
            fragment_bytes: self.fragment_bytes,
            ready: Vec::new(),
            cursor: 0,
        })
    }
}

impl crate::OrderedStrategy for FifoSingleFrameStrategy {
    fn target_bytes(&self) -> usize {
        self.fragment_bytes
    }

    fn flush_threshold(&self, _pending_bytes: usize) -> usize {
        self.fragment_bytes
    }

    fn begin(&mut self, ready: &[usize], _queues: &dyn crate::OrderedQueues) {
        self.ready.clear();
        self.ready.extend_from_slice(ready);
        self.cursor = 0;
    }

    fn plan(
        &mut self,
        queues: &dyn crate::OrderedQueues,
        grants: &mut Vec<crate::OutboxGrant>,
    ) -> bool {
        grants.clear();
        while let Some(&outbox) = self.ready.get(self.cursor) {
            if let Some(bundle) = queues.front_bundle(outbox) {
                grants.push(crate::OutboxGrant::single_frame(
                    outbox,
                    bundle,
                    self.fragment_bytes,
                ));

                return true;
            }

            self.cursor += 1;
        }

        false
    }

    fn exclude(&mut self, outbox: usize) {
        self.ready.retain(|&index| index != outbox);
    }

    fn commit(&mut self, _queues: &dyn crate::OrderedQueues) {}

    fn reset(&mut self) {
        self.ready.clear();
        self.cursor = 0;
    }
}

#[derive(Debug, Clone, Copy)]
enum AdversarialMode {
    OutOfBounds,
    DuplicateOutbox,
    WrongBundle,
    ZeroBudgets,
    RefuseProgress,
}

#[derive(Debug)]
struct AdversarialFactory(AdversarialMode);

struct AdversarialStrategy {
    mode: AdversarialMode,
    ready: Vec<usize>,
}

impl crate::OrderedStrategyFactory for AdversarialFactory {
    fn create(&self) -> Box<dyn crate::OrderedStrategy> {
        Box::new(AdversarialStrategy {
            mode: self.0,
            ready: Vec::new(),
        })
    }
}

impl crate::OrderedStrategy for AdversarialStrategy {
    fn target_bytes(&self) -> usize {
        0
    }

    fn flush_threshold(&self, _pending_bytes: usize) -> usize {
        0
    }

    fn begin(&mut self, ready: &[usize], _queues: &dyn crate::OrderedQueues) {
        self.ready.clear();
        self.ready.extend_from_slice(ready);
    }

    fn plan(
        &mut self,
        queues: &dyn crate::OrderedQueues,
        grants: &mut Vec<crate::OutboxGrant>,
    ) -> bool {
        grants.clear();

        let Some(&first) = self.ready.first() else {
            return false;
        };
        let Some(bundle) = queues.front_bundle(first) else {
            return false;
        };

        match self.mode {
            AdversarialMode::OutOfBounds => {
                grants.push(crate::OutboxGrant::single_frame(999, bundle, 1024));

                true
            }
            AdversarialMode::DuplicateOutbox => {
                grants.push(crate::OutboxGrant::single_frame(first, bundle, 1024));
                grants.push(crate::OutboxGrant::single_frame(first, bundle, 1024));

                true
            }
            AdversarialMode::WrongBundle => {
                grants.push(crate::OutboxGrant::single_frame(
                    first,
                    Bundle::Key(999),
                    1024,
                ));

                true
            }
            AdversarialMode::ZeroBudgets => {
                grants.push(crate::OutboxGrant {
                    outbox: first,
                    bundle,
                    byte_budget: 0,
                    fragment_size: 0,
                    min_fragment: 0,
                    max_frames: Some(0),
                });

                true
            }
            AdversarialMode::RefuseProgress => false,
        }
    }

    fn exclude(&mut self, _outbox: usize) {}

    fn commit(&mut self, _queues: &dyn crate::OrderedQueues) {}

    fn reset(&mut self) {
        self.ready.clear();
    }
}

#[test]
fn should_support_an_alternative_fifo_single_frame_ordered_strategy() {
    let factory = FifoSingleFrameFactory {
        fragment_bytes: 1024,
    };
    let mut fixture = BatchFixture::with_strategy(&factory);
    let large = vec![9_u8; 2500];

    fixture.write(ROUTE, Bundle::Common, &[1]);
    fixture.write(ROUTE, Bundle::Common, &[2]);
    fixture.write(ROUTE, Bundle::Key(1), &large);
    fixture.write(OTHER, Bundle::Common, &[3]);

    let batches = fixture.take_batches();

    // 1 batch for [1], 1 batch for [2], 3 fragment batches for `large`, 1 batch for [3].
    assert_eq!(batches.len(), 6);
    assert_eq!(
        BatchFixture::collect_payloads(&batches, ROUTE.channel),
        vec![vec![1], vec![2], large]
    );
    assert_eq!(
        BatchFixture::collect_payloads(&batches, OTHER.channel),
        vec![vec![3]]
    );
}

#[test]
fn should_preserve_all_frames_and_order_against_adversarial_ordered_strategies() {
    for mode in [
        AdversarialMode::OutOfBounds,
        AdversarialMode::DuplicateOutbox,
        AdversarialMode::WrongBundle,
        AdversarialMode::ZeroBudgets,
        AdversarialMode::RefuseProgress,
    ] {
        let factory = AdversarialFactory(mode);
        let mut fixture = BatchFixture::with_strategy(&factory);

        fixture.write(ROUTE, Bundle::Common, &[10, 11]);
        fixture.write(ROUTE, Bundle::Key(1), &[20, 21]);
        fixture.write(OTHER, Bundle::Common, &[30, 31]);

        let mut batches = Vec::new();
        let mut guard = 0;

        while !fixture.storage().is_empty() {
            guard += 1;
            assert!(guard < 64, "adversarial strategy {mode:?} stalled progress");
            batches.extend(fixture.flush_batches());
        }

        assert_eq!(
            BatchFixture::collect_payloads(&batches, ROUTE.channel),
            vec![vec![10, 11], vec![20, 21]],
            "mode {mode:?} must preserve ROUTE frames without drops or duplicates"
        );
        assert_eq!(
            BatchFixture::collect_payloads(&batches, OTHER.channel),
            vec![vec![30, 31]],
            "mode {mode:?} must preserve OTHER frames without drops or duplicates"
        );
    }
}
