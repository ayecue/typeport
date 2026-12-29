using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class HandshakeChannel(
    Transport transport,
    ProtocolDefinition protocol,
    ProviderRouter router
)
    : ProviderChannel(
        transport,
        FixtureSetup.CopyBinding(protocol, Login.Binding),
        router,
        new ChannelOptions { WithoutHealthCheck = true },
        router
    );
