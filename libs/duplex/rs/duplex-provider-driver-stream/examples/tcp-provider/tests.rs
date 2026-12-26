use std::time::Duration;

use duplex_client::Client;
use duplex_client_driver_stream::ClientStream;
use duplex_test_support::fixtures::calculator_client::{Add, Confirm, User};
use duplex_test_support::fixtures::login_client::{Credentials, Member};
use tokio::time::timeout;

use super::*;

#[test]
fn should_retry_on_listen_after_login() {
    LocalRuntime::run(async {
        let (client, provider) = tokio::io::duplex(1024);
        let (reader, writer) = tokio::io::split(provider);
        let owner = ProviderStream::prepare(reader, writer, StreamOptions::default());
        let (reader, writer) = tokio::io::split(client);
        let peer = ClientStream::prepare(reader, writer, StreamOptions::default());
        let server = task::spawn_local(Server::serve(owner));
        let client =
            Client::<User, _>::new(peer.transport(), ChannelOptions::without_health_checks());

        client.handle(move |request: Confirm, response, _| {
            assert_eq!(request.question, "add 2 and 3?");
            response.respond(true);
        });

        let user = client.connect().unwrap();
        let transport = peer.start().unwrap();

        timeout(Duration::from_secs(5), async {
            let sum = user.send(&Add { a: 2, b: 3 }).unwrap();

            transport.drain().await.unwrap();

            let login = |token: &str| {
                Client::<Member, _>::new(&transport, ChannelOptions::without_health_checks())
                    .open(&Credentials {
                        user: "ada".into(),
                        token: token.into(),
                    })
                    .unwrap()
            };
            let denied = login("wrong");

            denied.close_event().await;
            drop(denied);
            assert!(user.connection().is_none());

            let member = login("t0k");

            assert_eq!(sum.await, Ok(5));
            assert!(member.connection().is_some());
        })
        .await
        .unwrap();
        server.abort();
    });
}
