use std::cell::Cell;

use duplex_test_support::fixtures::calculator_provider::Confirm;
use tokio::sync::oneshot;
use tokio::time::timeout;

use super::*;

#[test]
fn should_send_three_large_logs_before_confirming_a_pause() {
    LocalRuntime::run(async {
        let (client, provider) = tokio::io::duplex(32 * 1024);
        let (reader, writer) = tokio::io::split(client);
        let owner = ClientStream::prepare(reader, writer, StreamOptions::default());
        let (reader, writer) = tokio::io::split(provider);
        let peer = ProviderStream::prepare(reader, writer, StreamOptions::default());
        let calculator = Provider::<Calculator, _>::new(
            peer.transport(),
            ChannelOptions::without_health_checks(),
        );
        let (ready, active) = oneshot::channel();
        let ready = Cell::new(Some(ready));

        calculator.subscribe_ack(move |_| ready.take().unwrap().send(()).unwrap());

        let count = Rc::new(Cell::new(0));
        let received = Rc::clone(&count);

        calculator.subscribe::<IncomingLog>(move |message, _| {
            assert_eq!(message.text.len(), 3 << 20);
            received.set(received.get() + 1);
        });

        let calculator = calculator.listen().unwrap();
        let _transport = peer.start().unwrap();
        let user = task::spawn_local(Benchmark::serve_user(owner, "owned"));

        timeout(Duration::from_secs(10), async {
            active.await.unwrap();

            let request = calculator
                .send(&Confirm {
                    question: "pause?".into(),
                })
                .unwrap();

            assert_eq!(request.await, Ok(true));
            assert_eq!(count.get(), 3);
        })
        .await
        .unwrap();
        user.abort();
    });
}
