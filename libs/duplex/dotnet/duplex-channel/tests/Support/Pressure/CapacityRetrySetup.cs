using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Channel;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Pressure;

public abstract class CapacityRetrySetup
{
    private protected readonly Hub hub;
    private protected long now;

    private protected CapacityRetrySetup() => hub = new Hub(() => now);

    private sealed class Endpoint : IEndpoint
    {
        public bool IsClosed => false;
        public bool HasPendingPeerClose => false;

        public void Start(ErrorCode? failure) => Assert.Null(failure);

        public void Receive(InboundSlice slice) => Assert.Fail();

        public void HandleDisconnect() => Assert.Fail();

        public void Close(ErrorCode reason) => Assert.Fail();
    }

    private protected static CapacityRetry CreateRetry(Hub hub)
    {
        var owner = Transport.Prepare(hub, new MemoryDriver());
        var route = new EndpointRoute(owner.Transport, 1, Role.Client, Capabilities.None);
        var retry = new CapacityRetry(route);
        route.Attach(new Endpoint(), null, null);
        owner.Start();
        return retry;
    }
}
