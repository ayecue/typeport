use duplex_core::ConnectionId;
use duplex_strategy::{BindingId, Bundle, FrameId};

use super::Storage;
use crate::definition::Role;
use crate::frame::Route;
use crate::output::delivery::storage::{Binding, StoredFrame};

#[test]
fn should_preserve_ordered_boundaries_across_rollover_and_route_release() {
    let mut storage = Storage::default();
    let route = Route {
        from: Role::Provider,
        channel: 1,
        connection: ConnectionId::new(1),
    };
    let other = Route {
        connection: ConnectionId::new(2),
        ..route
    };
    let [first, sibling] = [route, other].map(|route| {
        let id = FrameId::allocate().unwrap();
        let binding = Binding {
            id: BindingId::allocate().unwrap(),
            owner: 0,
            bundle: Bundle::Common,
            limit: 80,
        };

        storage.insert(
            id,
            StoredFrame {
                binding,
                route,
                key: 1,
                bytes: Box::new([1, 2, 3]),
                ordered_end: None,
            },
        );

        id
    });

    let start = u64::MAX - 8;

    for id in [first, sibling] {
        let frame = storage.find_mut(id).unwrap();

        assert!(frame.is_blocked_by_ordered_output(start, 10));
        assert!(frame.is_blocked_by_ordered_output(0, 21));
    }

    storage.release_route(route);
    assert_eq!(storage.bytes(), 3);
    assert!(storage.find(first).is_none());

    let remaining = storage.find_mut(sibling).unwrap();

    assert!(!remaining.is_blocked_by_ordered_output(1, 20));
    assert!(!remaining.is_blocked_by_ordered_output(2, 19));
}
