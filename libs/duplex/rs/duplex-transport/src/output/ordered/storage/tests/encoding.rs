use duplex_core::ConnectionId;
use typecast_binary::BinaryWriter;

use crate::frame::{BatchWriter, CORE_MAJOR, Route, SliceKey};
use crate::output::ordered::test_support::{ANY_SIZE, ROUTE};
use crate::output::ordered::{NextBatch, OrderedPass, OrderedStorage};
use crate::{Bundle, RecordCapacity};

#[test]
fn should_preserve_the_driver_prefix_and_alias_on_an_exact_fit() {
    let route = Route {
        channel: u32::MAX,
        connection: ConnectionId::new(u32::MAX),
        ..ROUTE
    };

    for size in [0, 1, 127, 128, 16_383, 16_384, 63 * 1024] {
        let mut storage = OrderedStorage::with_reserved_header(16);
        let mut pass = OrderedPass::default();
        let mut record = BinaryWriter::new();
        let body = vec![47; size];

        for key in [SliceKey::Announcement(1, route), SliceKey::Alias(1)] {
            let mut frame = BinaryWriter::new();
            let mut expected = BinaryWriter::new();

            frame.write_byte(1);
            frame.write_length(size).unwrap();
            frame.write_raw(&body);
            BatchWriter::new(&mut expected, CORE_MAJOR, 1)
                .unwrap()
                .write_slice(key, frame.as_slice(), 0)
                .unwrap();
            storage
                .encode(route, Bundle::Common, 0, ANY_SIZE, |frames| {
                    frames.write_raw(1, &body)
                })
                .unwrap();

            for available in [expected.len() - 1, expected.len()] {
                pass.set_capacity(Some(RecordCapacity {
                    available,
                    limit: usize::MAX,
                }));
                pass.begin(&mut storage);

                let result = pass.take_next(&mut storage, &mut record);

                OrderedPass::end(&mut storage);

                if available < expected.len() {
                    assert!(matches!(result, NextBatch::WaitForCapacity));
                    assert_eq!(storage.pending_bytes(), frame.len());
                } else {
                    let NextBatch::Ready { start } = result else {
                        panic!("expected an exact fit")
                    };

                    assert!(start >= 16);
                    assert_eq!(&record.as_slice()[start..], expected.as_slice());
                    assert!(storage.is_empty());
                }
            }
        }
    }
}
