use duplex_core::{Channel, ChannelOptions};
use duplex_driver_stream::StreamDriver;
use duplex_test_support::fixtures::calculator_client::{Log, Progress, User};
use duplex_test_support::local::run_local;
use tokio::net::TcpStream;
use tokio::sync::mpsc;

fn main() {
    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|port| port.parse().ok())
        .expect("the calculator's port is given");

    run_local(async move {
        let stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("the calculator accepts");
        let transport = StreamDriver::from_tcp(stream).expect("the connection is set up");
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
