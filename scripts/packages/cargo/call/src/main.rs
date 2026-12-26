use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_worker::{ClientWorker, MemoryPair};
use duplex_provider::Provider;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_scheduler::TokioScheduler;
use duplex_transport::TransportOptions;
use sample_client::calculator_client::{Add, User, UserChannel};
use sample_provider::calculator_v1_provider::{self, Calculator};
use tokio::runtime::Builder;
use tokio::task::LocalSet;
use tokio::time::timeout;

fn main() {
    let runtime = Builder::new_current_thread().enable_time().build().unwrap();

    LocalSet::new().block_on(&runtime, async {
        let (client, server) = MemoryPair::new(TokioScheduler::new(), ClientWorker, ProviderWorker)
            .prepare(TransportOptions::new(), TransportOptions::new());
        let options = ChannelOptions::without_health_checks();
        let provider = Provider::<Calculator, _>::new(server.transport(), options.clone());

        provider.handle(|message: calculator_v1_provider::Add, reply, _| {
            reply.respond(message.a + message.b);
        });

        let _listener = provider.listen().unwrap();
        let user = Client::<User, _>::new(client.transport(), options)
            .connect()
            .unwrap();
        let _transports = (client.start().unwrap(), server.start().unwrap());
        let result = user.send_add(&Add { a: 20, b: 22 }).unwrap();

        assert_eq!(
            timeout(Duration::from_secs(5), result).await.unwrap(),
            Ok(42)
        );
    });
}
