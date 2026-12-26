use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_core::{ErrorCode, Message, Protocol};
use duplex_provider::Provider;
use duplex_provider_driver_websocket::{ProviderOptions, WebSocketListener};
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_provider::{Calculation, Calculator, Log};
use duplex_test_support::frames::{Frame, Version};
use duplex_test_support::local::LocalRuntime;
use futures_util::SinkExt;
use tokio::time::timeout;

use crate::support::batch::BatchFixture;
use crate::support::client::{DEADLINE, RawWebSocketClient};

#[test]
fn should_deliver_everything_before_a_peer_close_when_the_socket_closes() {
    const LOG_COUNT: usize = 3000;

    LocalRuntime::run(async {
        let mut server = WebSocketListener::bind("127.0.0.1:0", ProviderOptions::default())
            .await
            .unwrap();
        let mut client = RawWebSocketClient::connect(server.local_addr(), "/duplex", None)
            .await
            .unwrap();
        let prepared = server.accept().await.unwrap();
        let calculator = Provider::<Calculator, _>::new(
            prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let logs = Rc::clone(&events);
        let ends = Rc::clone(&events);

        calculator.subscribe::<Log>(move |log, _| logs.borrow_mut().push(log.text.to_owned()));
        calculator
            .subscribe_close(move |end| ends.borrow_mut().push(format!("{:?}", end.reason())));

        let transport = prepared.start().unwrap();
        let open = Frame::Open {
            id: 7,
            core: Version { major: 1, minor: 0 },
            protocol: Version { major: 1, minor: 1 },
            fingerprint: Calculation::VERSIONS[1].fingerprint,
            payload: Vec::new(),
        };

        client
            .send(BatchFixture::encode_calculator(0, vec![open]))
            .await
            .unwrap();
        timeout(DEADLINE, async {
            while calculator.connection().is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();

        let mut frames = (0..LOG_COUNT)
            .map(|index| Frame::Message {
                type_id: Log::ID,
                id: None,
                body: BinaryCodec::encode_bytes(&Log {
                    text: index.to_string().into(),
                }),
            })
            .collect::<Vec<_>>();

        frames.push(Frame::Close {
            reason: ErrorCode::Denial.into(),
        });

        let connection = calculator.connection().unwrap().value();

        client
            .send(BatchFixture::encode_calculator(connection, frames))
            .await
            .unwrap();
        client.close(None).await.unwrap();
        timeout(DEADLINE, transport.driver().disconnect_event())
            .await
            .unwrap();

        let mut expected = (0..LOG_COUNT)
            .map(|index| index.to_string())
            .collect::<Vec<_>>();

        expected.extend(["Denial".to_owned(), "ConnectionLoss".to_owned()]);
        assert_eq!(*events.borrow(), expected);
        assert_eq!(transport.end_details().unwrap().failure, None);
    });
}
