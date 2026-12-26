use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_websocket::{BrowserConnector, MessageLimits};
use duplex_core::ErrorCode;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_transport::TransportOptions;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::support::socket::MockSocket;

#[wasm_bindgen_test]
async fn should_resume_the_first_record_after_browser_buffer_pressure() {
    use std::time::Duration;

    use duplex_scheduler::Clock;
    use duplex_transport::Driver;

    for secured in [
        false,
        #[cfg(feature = "security")]
        true,
    ] {
        let socket = MockSocket::create(0);
        let limits = MessageLimits::default().with_max_pending_bytes(1024);
        let options = TransportOptions::default();
        let prepared = if secured {
            #[cfg(feature = "security")]
            {
                BrowserConnector::adopt_socket_with_security(
                    socket.clone().into(),
                    limits,
                    duplex_transport::Security::new(duplex_transport::SecurityRole::Initiator),
                    options,
                )
            }

            #[cfg(not(feature = "security"))]
            unreachable!()
        } else {
            BrowserConnector::adopt_socket(socket.clone().into(), limits, options)
        };
        let channel = Client::<User, _>::new(
            prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let transport = prepared.start().unwrap();

        socket.set_buffered_amount(1023);
        socket.open();

        let clock = transport.driver().scheduler();

        clock.sleep(Duration::from_millis(25)).await;
        assert_eq!(socket.sent_count(), 0);
        assert_eq!(transport.end_reason(), None);
        socket.set_buffered_amount(0);
        clock.sleep(Duration::from_millis(30)).await;
        assert_eq!(socket.sent_count(), 1);
        assert_eq!(channel.close_reason(), None);
    }
}

#[wasm_bindgen_test]
async fn should_end_the_transport_when_the_browser_refuses_a_batch() {
    for (max_pending_bytes, fails_send, reason) in [
        (8, false, ErrorCode::Overload),
        (1024, true, ErrorCode::ConnectionLoss),
    ] {
        let socket = MockSocket::create(0);

        socket.set_fail_send(fails_send);

        let prepared = BrowserConnector::adopt_socket(
            socket.clone().into(),
            MessageLimits::default().with_max_pending_bytes(max_pending_bytes),
            TransportOptions::default(),
        );
        let channel = Client::<User, _>::new(
            prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let transport = prepared.start().unwrap();

        assert_eq!(transport.end_reason(), None);
        socket.open();

        assert_eq!(channel.close_event().await, reason);
        assert_eq!(transport.end_reason(), Some(reason));
        assert_eq!(socket.sent_count(), 0);
        assert!(!socket.has_listeners());
        assert_eq!(socket.closed_code(), 1000);
    }
}
