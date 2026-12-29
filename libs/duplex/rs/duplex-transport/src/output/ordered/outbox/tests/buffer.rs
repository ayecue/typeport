use duplex_core::ConnectionId;

use super::Outbox;
use crate::Bundle;
use crate::output::ordered::test_support::{BatchFixture, ROUTE};

#[test]
fn should_exclude_prepended_bytes_from_ordered_progress_across_connections() {
    let mut outbox = Outbox::new(ROUTE.from, ROUTE.channel, 0);
    let first = outbox.create_route(ConnectionId::new(1));
    let second = outbox.create_route(ConnectionId::new(2));
    let start = outbox.unsent_start;

    outbox.frames_mut().write_raw(&[0, 1, 42]);
    outbox.append(second.connection, Bundle::Common, start + 3, start);
    assert_eq!(outbox.progress(), (0, 3, false));
    outbox.prepend_delivery(first, Bundle::Common, vec![Box::new([0, 1, 1])]);
    assert_eq!(outbox.progress(), (0, 3, true));
    outbox.take(start + 3);
    assert_eq!(outbox.progress(), (0, 3, false));
    outbox.take(start + 6);
    assert_eq!(outbox.progress(), (3, 0, false));
}

#[test]
fn should_compact_complete_frames_and_a_fragment_after_commit() {
    let mut fixture = BatchFixture::default();
    let payloads = [
        vec![1; 40_000],
        vec![2; 40_000],
        vec![3; 40_000],
        vec![4; 120_000],
    ];

    for payload in &payloads {
        fixture.write(ROUTE, Bundle::Common, payload);
    }

    let batches = fixture.take_batches();

    assert_eq!(
        BatchFixture::collect_payloads(&batches, ROUTE.channel),
        payloads
    );
}
