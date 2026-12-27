use std::cell::Cell;

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_stream::{ClientStream, StreamOptions};
use duplex_test_support::fixtures::calculator_client::{Log, Progress, User};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Security, SecurityRole};

const USER_IDENTITY: [u8; 32] = [1; 32];
const CALCULATOR_IDENTITY: [u8; 32] = [2; 32];

fn main() {
    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|port| port.parse().ok())
        .expect("the calculator's port is given");
    let is_secure = std::env::args().nth(2).as_deref() == Some("secure");

    LocalRuntime::run(async move {
        let mut options = StreamOptions::default();

        if is_secure {
            let security = Security::new(SecurityRole::Initiator)
                .with_identity(USER_IDENTITY)
                .with_pinned_keys(vec![Security::derive_public_key(CALCULATOR_IDENTITY)])
                .with_batch_signatures();

            options = options.with_security(security);
        }

        let owner = ClientStream::connect(("127.0.0.1", port), options)
            .await
            .expect("the calculator accepts");
        let client = Client::<User, _>::new(owner.transport(), ChannelOptions::default());
        let did_report = Cell::new(false);

        client.subscribe::<Progress>(move |message, _next| {
            if !did_report.replace(true) {
                println!("{:?}", message.phase);
            }
        });

        let channel = client.connect().unwrap();
        let _transport = owner.start().unwrap();

        channel
            .send(&Log {
                text: "from rust".into(),
            })
            .expect("the log is sent");

        println!("{:?}", channel.close_event().await);
    });
}
