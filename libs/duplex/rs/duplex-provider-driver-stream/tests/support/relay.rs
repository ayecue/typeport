use duplex_core::{Peer, Protocol, Role};
use duplex_local_messaging::Port;
use duplex_test_support::fixtures::calculator_provider;
use duplex_transport::{Driver, Transport};
use tokio::task::JoinHandle;

pub const CALCULATOR_CHANNEL_ID: u32 =
    <<calculator_provider::Calculator as Peer>::Protocol as Protocol>::CHANNEL_ID;

pub struct RelayFixture;

impl RelayFixture {
    pub fn spawn(
        client: &Transport<impl Driver>,
        provider: &Transport<impl Driver>,
    ) -> JoinHandle<()> {
        Self::spawn_channel(client, provider, CALCULATOR_CHANNEL_ID)
    }

    pub fn spawn_channel(
        client: &Transport<impl Driver>,
        provider: &Transport<impl Driver>,
        channel_id: u32,
    ) -> JoinHandle<()> {
        let mut client_port = None;
        let mut provider_port = None;
        let client_relay =
            duplex_relay::Relay::spawn_channel(client, channel_id, Role::Provider, |port| {
                client_port = Some(port);
            });
        let provider_relay =
            duplex_relay::Relay::spawn_channel(provider, channel_id, Role::Client, |port| {
                provider_port = Some(port);
            });
        let join = Self::join_ports(
            client_port.expect("the client port"),
            provider_port.expect("the provider port"),
        );

        tokio::task::spawn_local(async move {
            tokio::join!(client_relay, provider_relay, join);
        })
    }

    async fn join_ports(first: Port, second: Port) {
        let (mut first_sender, mut first_receiver) = first.split();
        let (mut second_sender, mut second_receiver) = second.split();
        let forward_first = async move {
            while let Some(batch) = first_receiver.receive_pending().await {
                if second_sender.send(batch.bytes()).await.is_err()
                    || second_sender.flush().await.is_err()
                {
                    break;
                }

                batch.acknowledge();
            }
        };
        let forward_second = async move {
            while let Some(batch) = second_receiver.receive_pending().await {
                if first_sender.send(batch.bytes()).await.is_err()
                    || first_sender.flush().await.is_err()
                {
                    break;
                }

                batch.acknowledge();
            }
        };

        tokio::select! {
            () = forward_first => {}
            () = forward_second => {}
        }
    }
}
