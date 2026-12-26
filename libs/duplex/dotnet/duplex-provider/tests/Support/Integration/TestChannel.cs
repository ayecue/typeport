using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests.Integration;

internal sealed class TestChannel(
    Transport transport,
    ProtocolBinding binding,
    IConnectionHandler? handler
)
    : ProviderChannel(
        transport,
        binding,
        Router.None,
        new ProviderOptions(new ChannelOptions { WithoutHealthCheck = true }),
        handler
    );
