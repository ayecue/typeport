using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Vault.Provider;

namespace Typeport.Duplex.Tests;

public abstract class SecurityRoutingSetup
{
    private protected readonly Hub hub = TransportSetup.CreateHub(() => 0);
    private protected readonly QueuingDriver driver = new();
    private protected readonly List<string> events = [];

    private protected Transport CreateTransport(SecurityLevel? level) =>
        new(hub, driver, level == null ? null : new RecordSecurity(level: level.Value));

    private protected KeeperChannel CreateKeeper(Transport transport)
    {
        var channel = new KeeperChannel(
            transport,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        channel.OnAck += _ => events.Add("ack");
        channel.OnClose += reason => events.Add($"close:{reason}");
        return channel;
    }
}
