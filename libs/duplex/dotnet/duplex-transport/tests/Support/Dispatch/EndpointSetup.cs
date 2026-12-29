using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public abstract class EndpointSetup
{
    private protected readonly Hub hub;
    private protected readonly ControlledDriver driver = new();
    private protected readonly Transport transport;
    private protected readonly EndpointDispatch first;
    private protected readonly EndpointDispatch second;
    private protected readonly List<string> events = [];
    private protected long now;

    private protected EndpointSetup()
    {
        hub = TransportSetup.CreateHub(() => now);
        transport = new Transport(hub, driver);
        first = new EndpointDispatch(hub, transport.Order);
        second = new EndpointDispatch(hub, transport.Order);
    }
}
