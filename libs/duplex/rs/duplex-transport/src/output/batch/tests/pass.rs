use typecast_binary::BinaryWriter;

use crate::Bundle;
use crate::frame::Route;
use crate::output::batch::BatchStorage;
use crate::output::batch::test_support::{ANY_SIZE, BatchFixture, OTHER, ROUTE};

#[test]
fn should_match_batch_traces() {
    let traces: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("TYPEPORT_TESTS"),
        "/duplex/fixtures/batches.json"
    )))
    .unwrap();

    for (name, turns) in traces.as_object().unwrap() {
        let mut fixture = BatchFixture::default();

        for (index, turn) in turns.as_array().unwrap().iter().enumerate() {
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
    use crate::output::batch::{BatchPass, NextBatch};
    use crate::output::delivery::DeliverySelection;

    let mut storage = BatchStorage::default();
    let mut pass = BatchPass::default();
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
    BatchPass::end(&mut storage);
    storage
        .encode(OTHER, Bundle::Common, 0, ANY_SIZE, |frames| {
            frames.write_raw(0, &[1])
        })
        .unwrap();
    assert!(!pass.can_select(&storage));

    pass.set_capacity(None);
    pass.begin(&storage);
    assert!(matches!(
        pass.take_next(&mut storage, &mut batch),
        NextBatch::Ready { .. }
    ));
    BatchPass::end(&mut storage);
    assert!(!pass.can_select(&storage));

    pass.begin(&storage);
    assert!(matches!(
        pass.take_next(&mut storage, &mut batch),
        NextBatch::Ready { .. }
    ));
    BatchPass::end(&mut storage);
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
