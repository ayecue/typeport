use duplex_core::ErrorCode;
use duplex_test_support::Recorder;
use duplex_test_support::fixtures::calculator_provider::{Add, Log};
use duplex_test_support::fixtures::tracking_provider::Echo;
use duplex_transport::TransportOptions;

use crate::support::end_of_stream::EndOfStreamFixture;
use crate::support::lifecycle::{LifecycleDriver, MAX_BUFFERED_BYTES};
use crate::support::teardown::TeardownFixture;

#[test]
fn should_end_the_driver_and_monitors_after_a_pending_peer_close() {
    for options in TeardownFixture::create_configurations() {
        let fixture = EndOfStreamFixture::create(options);

        fixture.receive_fragment();
        fixture.receive_log_and_close();
        fixture.transport.driver().open_calculator(8);
        fixture.transport.downgrade().handle_end_of_stream();

        assert_eq!(
            fixture.transport.end_reason(),
            Some(ErrorCode::ConnectionLoss)
        );
        assert_eq!(fixture.transport.driver().end_calls(), 0);
        assert!(fixture.events.borrow().is_empty());
        fixture.assert_ending();

        LifecycleDriver::drain_tasks(&fixture.clock);

        assert_eq!(
            *fixture.events.borrow(),
            ["log", "Denial", "driver", "ConnectionLoss"]
        );
        assert_eq!(fixture.calculator.connection(), None);
        assert_eq!(fixture.transport.driver().end_calls(), 1);
        TeardownFixture::assert_monitoring(&fixture.transport, &fixture.tracker);
    }
}

#[test]
fn should_interrupt_a_pending_peer_close_on_disconnect() {
    for options in TeardownFixture::create_configurations() {
        let fixture = EndOfStreamFixture::create(options);

        fixture.receive_fragment();
        fixture.receive_log_and_close();
        fixture.transport.downgrade().handle_end_of_stream();
        fixture.transport.downgrade().handle_disconnect();

        assert_eq!(*fixture.events.borrow(), ["driver", "ConnectionLoss"]);
        LifecycleDriver::drain_tasks(&fixture.clock);
        assert_eq!(fixture.events.borrow().len(), 2);
        TeardownFixture::assert_monitoring(&fixture.transport, &fixture.tracker);
    }
}

#[test]
fn should_discard_pending_deliveries_when_the_channel_closes_locally() {
    let fixture = EndOfStreamFixture::create(TransportOptions::new());

    fixture.receive_fragment();
    fixture.receive_log_and_close();
    fixture.transport.downgrade().handle_end_of_stream();
    fixture.calculator.close(ErrorCode::Cancellation);
    LifecycleDriver::drain_tasks(&fixture.clock);

    assert_eq!(*fixture.events.borrow(), ["ConnectionLoss", "driver"]);
}

#[test]
fn should_end_the_transport_after_a_peer_close_handler_panics() {
    let fixture = EndOfStreamFixture::create(TransportOptions::new());

    fixture.calculator.subscribe_close(|end| {
        assert_ne!(end.reason(), ErrorCode::Denial, "peer close");
    });
    fixture.receive_fragment();
    fixture.receive_log_and_close();
    fixture.transport.downgrade().handle_end_of_stream();
    TeardownFixture::catch(|| LifecycleDriver::drain_tasks(&fixture.clock));

    assert_eq!(
        *fixture.events.borrow(),
        ["log", "Denial", "driver", "ConnectionLoss"]
    );
}

#[test]
fn should_finish_a_peer_close_behind_requests_that_wait_for_capacity() {
    for is_sibling in [false, true] {
        let fixture = EndOfStreamFixture::create(TransportOptions::new());
        let (requests, record_request) = Recorder::create();
        let record_echo = record_request.clone();

        fixture
            .calculator
            .handle(move |_: Add, _, _| record_request("add"));
        fixture
            .tracker
            .handle(move |_: Echo, _, _| record_echo("echo"));
        fixture.transport.driver().set_pressure(MAX_BUFFERED_BYTES);
        if is_sibling {
            fixture.receive_echo();
        } else {
            fixture.receive_add();
        }

        LifecycleDriver::drain_tasks(&fixture.clock);
        assert!(requests.borrow().is_empty());
        fixture.receive_log_and_close();
        LifecycleDriver::drain_tasks(&fixture.clock);
        fixture.transport.downgrade().handle_end_of_stream();
        LifecycleDriver::drain_tasks(&fixture.clock);

        assert_eq!(
            *fixture.events.borrow(),
            ["log", "Denial", "driver", "ConnectionLoss"]
        );
        assert!(requests.borrow().is_empty());
    }
}

#[test]
fn should_finish_a_peer_close_after_an_incomplete_fragment_of_its_channel() {
    let fixture = EndOfStreamFixture::create(TransportOptions::new());

    fixture.receive_fragment();
    fixture.receive_log_fragment();
    fixture.receive_log_and_close();
    fixture.transport.downgrade().handle_end_of_stream();
    LifecycleDriver::drain_tasks(&fixture.clock);

    assert_eq!(
        *fixture.events.borrow(),
        ["log", "Denial", "driver", "ConnectionLoss"]
    );
}

#[test]
fn should_disconnect_at_once_without_a_pending_peer_close() {
    let fixture = EndOfStreamFixture::create(TransportOptions::new());
    let (logs, record_log) = Recorder::create();

    fixture
        .calculator
        .subscribe::<Log>(move |log, _| record_log(log.text.to_owned()));
    fixture.receive_fragment();
    fixture.transport.downgrade().handle_end_of_stream();

    assert_eq!(*fixture.events.borrow(), ["driver", "ConnectionLoss"]);
    assert!(logs.borrow().is_empty());
}
