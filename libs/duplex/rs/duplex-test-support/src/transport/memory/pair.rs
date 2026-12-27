use duplex_channel::ChannelOptions;
use duplex_client::{ClientChannel, ClientCodec};
use duplex_core::{ClientSide, Peer, Protocol, ProviderSide, Role};
use duplex_provider::{ProviderChannel, ProviderCodec};
use typecast_binary::Binary;

use super::{Memory, MemoryQueue};

impl Memory {
    pub fn create_pair<Client, Provider>() -> (
        ClientChannel<Client, Self>,
        ProviderChannel<Provider, Self>,
        MemoryQueue,
    )
    where
        Client: Peer<Side = ClientSide>,
        Provider: Peer<Side = ProviderSide>,
        Client::Protocol: ClientCodec<Binary> + Protocol<Open = ()>,
        Provider::Protocol: ProviderCodec<Binary>,
    {
        Self::create_pair_with_options::<Client, Provider>(ChannelOptions::default())
    }

    pub fn create_pair_with_options<Client, Provider>(
        options: ChannelOptions,
    ) -> (
        ClientChannel<Client, Self>,
        ProviderChannel<Provider, Self>,
        MemoryQueue,
    )
    where
        Client: Peer<Side = ClientSide>,
        Provider: Peer<Side = ProviderSide>,
        Client::Protocol: ClientCodec<Binary> + Protocol<Open = ()>,
        Provider::Protocol: ProviderCodec<Binary>,
    {
        Self::create_pair_between::<Client, Provider>(options.clone(), options)
    }

    pub fn create_connected_pair<Client, Provider>() -> (
        ClientChannel<Client, Self>,
        ProviderChannel<Provider, Self>,
        MemoryQueue,
    )
    where
        Client: Peer<Side = ClientSide>,
        Provider: Peer<Side = ProviderSide>,
        Client::Protocol: ClientCodec<Binary> + Protocol<Open = ()>,
        Provider::Protocol: ProviderCodec<Binary>,
    {
        Self::create_connected_pair_with_options::<Client, Provider>(ChannelOptions::default())
    }

    pub fn create_connected_pair_with_options<Client, Provider>(
        options: ChannelOptions,
    ) -> (
        ClientChannel<Client, Self>,
        ProviderChannel<Provider, Self>,
        MemoryQueue,
    )
    where
        Client: Peer<Side = ClientSide>,
        Provider: Peer<Side = ProviderSide>,
        Client::Protocol: ClientCodec<Binary> + Protocol<Open = ()>,
        Provider::Protocol: ProviderCodec<Binary>,
    {
        let (client, provider, queue) = Self::create_pair_with_options::<Client, Provider>(options);

        queue.deliver();

        (client, provider, queue)
    }

    pub fn create_pair_between<Client, Provider>(
        client: ChannelOptions,
        provider: ChannelOptions,
    ) -> (
        ClientChannel<Client, Self>,
        ProviderChannel<Provider, Self>,
        MemoryQueue,
    )
    where
        Client: Peer<Side = ClientSide>,
        Provider: Peer<Side = ProviderSide>,
        Client::Protocol: ClientCodec<Binary> + Protocol<Open = ()>,
        Provider::Protocol: ProviderCodec<Binary>,
    {
        let queue = MemoryQueue::default();
        let client = duplex_client::Client::new(&queue.create_transport(0, Role::Client), client)
            .connect()
            .unwrap();
        let provider =
            duplex_provider::Provider::new(&queue.create_transport(1, Role::Provider), provider)
                .listen()
                .unwrap();

        (client, provider, queue)
    }

    pub fn configure_pair<Client: Peer<Side = ClientSide>, Provider: Peer<Side = ProviderSide>>(
        configure: impl FnOnce(&mut duplex_provider::Provider<Provider, Self>),
    ) -> (
        ClientChannel<Client, Self>,
        ProviderChannel<Provider, Self>,
        MemoryQueue,
    )
    where
        Client::Protocol: ClientCodec<Binary> + Protocol<Open = ()>,
        Provider::Protocol: ProviderCodec<Binary>,
    {
        let (near, far, queue) = Self::create_transports();
        let client = duplex_client::Client::new(&near, ChannelOptions::default())
            .connect()
            .unwrap();
        let mut provider = duplex_provider::Provider::new(&far, ChannelOptions::default());

        configure(&mut provider);

        let listener = provider.listen().unwrap();

        queue.deliver();

        (client, listener, queue)
    }

    pub fn open_pair<Client, Provider>(
        options: ChannelOptions,
        open_payload: &<Client::Protocol as Protocol>::Open,
    ) -> (
        ClientChannel<Client, Self>,
        ProviderChannel<Provider, Self>,
        MemoryQueue,
    )
    where
        Client: Peer<Side = ClientSide>,
        Provider: Peer<Side = ProviderSide>,
        Client::Protocol: ClientCodec<Binary>,
        Provider::Protocol: ProviderCodec<Binary>,
    {
        let (near, far, queue) = Self::create_transports();
        let client = duplex_client::Client::new(&near, options.clone())
            .open(open_payload)
            .unwrap();
        let provider = duplex_provider::Provider::new(&far, options)
            .listen()
            .unwrap();

        (client, provider, queue)
    }
}
