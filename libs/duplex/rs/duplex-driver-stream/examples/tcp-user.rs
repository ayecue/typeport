use duplex_core::{Channel, ChannelOptions, Security, SecurityRole};
use duplex_driver_stream::StreamDriver;
use duplex_test_support::fixtures::calculator_client::{Log, Progress, User};
use duplex_test_support::local::run_local;
use tokio::net::TcpStream;
use tokio::sync::mpsc;

const USER_IDENTITY: [u8; 32] = [1; 32];
const CALCULATOR_IDENTITY: [u8; 32] = [2; 32];

fn main() {
    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|port| port.parse().ok())
        .expect("the calculator's port is given");
    let is_secure = std::env::args().nth(2).as_deref() == Some("secure");

    run_local(async move {
        let stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("the calculator accepts");
        let transport = if is_secure {
            let (reader, writer) = stream.into_split();
            let security = Security::new(SecurityRole::Initiator)
                .with_identity(USER_IDENTITY)
                .with_pinned_keys(vec![Security::derive_public_key(CALCULATOR_IDENTITY)])
                .with_batch_signatures();

            StreamDriver::create_secure_transport(reader, writer, security)
        } else {
            StreamDriver::from_tcp(stream).expect("the connection is set up")
        };
        let channel = Channel::<User, _>::new(&transport, ChannelOptions::default());
        let (progress_sender, mut phase_receiver) = mpsc::unbounded_channel();

        channel.subscribe::<Progress>(move |message, _next| {
            let _ = progress_sender.send(format!("{:?}", message.phase));
        });
        channel
            .send(&Log {
                text: "from rust".into(),
            })
            .expect("the log is sent");

        let phase = phase_receiver
            .recv()
            .await
            .expect("the calculator sends its progress");

        println!("{phase}");
        println!("{:?}", channel.close_event().await);
    });
}
