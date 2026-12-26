using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.TestSupport.Login.Client;
using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests;

public abstract class PeerSetup
{
    private protected readonly Hub hub = new(() => 0);
    private protected readonly Transport clientTransport;
    private protected readonly Transport providerTransport;

    private protected PeerSetup(TransportOptions? options = null)
    {
        var clientDriver = new PeerDriver(hub);
        var providerDriver = new PeerDriver(hub);
        clientTransport = new Transport(hub, clientDriver, options: options);
        providerTransport = new Transport(hub, providerDriver, options: options);
        clientDriver.Peer = providerDriver.Receiver;
        providerDriver.Peer = clientDriver.Receiver;
    }

    private protected ServiceChannel CreateService(IPayloadCodec? codec = null) =>
        new(providerTransport, new TokenRouter(), CreateOptions(codec));

    private protected MemberChannel CreateMember(string token, IPayloadCodec? codec = null) =>
        new(
            clientTransport,
            new TestSupport.Login.Client.Credentials("ada", token),
            CreateOptions(codec)
        );

    private static ChannelOptions CreateOptions(IPayloadCodec? codec) =>
        new()
        {
            WithoutHealthCheck = true,
            Codec = codec,
            Observer = ChannelMetricsCollector.Instance,
        };
}
