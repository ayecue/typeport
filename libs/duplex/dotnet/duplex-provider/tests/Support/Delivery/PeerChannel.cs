using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class PeerChannel(Transport transport, ProtocolDefinition protocol)
    : ProviderChannel(
        transport,
        FixtureSetup.CopyBinding(protocol, Tracking.Binding),
        Router.None,
        new ChannelOptions { WithoutHealthCheck = true }
    );
