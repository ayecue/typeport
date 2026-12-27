mod status;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::{Channel, ChannelOptions, SendOptions};
use duplex_client_strategy::{Delivery as _, Sender as _};
use duplex_core::Role;
use duplex_strategy_snapshot::{SnapshotLimits, SnapshotOptions, SnapshotStrategy};
use duplex_test_support::fixtures::tracking_client::{Event, Observer, Position};
use duplex_test_support::fixtures::tracking_provider::{self, Status, Tracker};
use duplex_test_support::{Memory, Recorder};
use duplex_transport::Bundle;
pub use status::ValidationStatus;

pub struct DeliveryFixture;

impl DeliveryFixture {
    pub const LIMITS: SnapshotLimits = SnapshotLimits {
        keys: 3,
        bytes: 160,
        update_bytes: 80,
    };
    pub const MANUAL: SnapshotOptions = SnapshotOptions {
        limits: Self::LIMITS,
        interval: None,
        max_age: Duration::from_millis(100),
    };

    pub fn create_event(text: &str) -> Event<'_> {
        Event { text: text.into() }
    }

    pub fn create_position(entity_id: u32, text: &str) -> Position<'_> {
        Position {
            entity_id,
            text: text.into(),
        }
    }

    pub fn record_updates(tracker: &Channel<Tracker, Memory>) -> Rc<RefCell<Vec<String>>> {
        let (records, record) = Recorder::create();
        let events = record.clone();

        tracker
            .subscribe::<tracking_provider::Event>(move |event, _| events(event.text.to_owned()));
        tracker.subscribe::<tracking_provider::Position>(move |update, _| {
            record(update.text.to_owned());
        });

        records
    }

    pub fn check_snapshot_turns(shared: bool) {
        let (observer, _tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
        let transport = queue.transport(Role::Client);
        let options = ChannelOptions::without_health_checks();
        let provider = duplex_provider::Provider::<Tracker, _>::new(&transport, options.clone())
            .listen()
            .unwrap();
        let _reverse =
            duplex_client::Client::<Observer, _>::new(&queue.transport(Role::Provider), options)
                .connect()
                .unwrap();

        queue.deliver();
        transport
            .register_strategy(SnapshotStrategy::new(Self::LIMITS))
            .unwrap();

        let updates = observer.sender().unwrap();

        updates
            .bind_delivery::<Position, SnapshotStrategy>(Self::MANUAL)
            .unwrap();
        queue.defer_completion(Role::Client);

        let text = "a".repeat(100_000);
        let send = |index: u32| {
            observer
                .send_with(
                    &Self::create_event(&text),
                    SendOptions {
                        bundle: Some(Bundle::Key(index % 2)),
                    },
                )
                .unwrap();
        };

        for index in 0..5 {
            send(index);
        }

        updates.submit(&Self::create_position(1, "update")).unwrap();
        updates.flush_delivery().unwrap();
        for index in 5..55 {
            for _ in 0..2 {
                if shared {
                    provider
                        .send(&Status {
                            entity_id: 1,
                            text: "next".into(),
                        })
                        .unwrap();
                }

                transport.driver().complete_write();
                queue.run_tasks();
            }

            send(index);
        }

        assert_eq!(
            transport
                .delivery_stats::<SnapshotStrategy>()
                .unwrap()
                .unwrap()
                .committed,
            1,
            "shared: {shared}"
        );
    }
}
