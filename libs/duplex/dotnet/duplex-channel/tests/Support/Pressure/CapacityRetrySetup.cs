using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Channel;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Pressure;

internal sealed class CapacityRetrySetup
{
    internal readonly Hub hub;
    internal long now;

    internal CapacityRetrySetup() => hub = new Hub(() => now);

    private sealed class Endpoint : IEndpoint
    {
        public bool IsClosed => false;
        public bool HasPendingPeerClose => false;

        public void Start(ErrorCode? failure) => Assert.Null(failure);

        public void Receive(InboundSlice slice) => Assert.Fail();

        public void HandleDisconnect() => Assert.Fail();

        public void Close(ErrorCode reason) => Assert.Fail();
    }

    internal static CapacityRetry CreateRetry(Hub hub)
    {
        var owner = Transport.Prepare(hub, new MemoryDriver());
        var route = new EndpointRoute(owner.Transport, 1, Role.Client, Capabilities.None);
        var retry = new CapacityRetry(route);
        route.Attach(new Endpoint(), null, null);
        owner.Start();
        return retry;
    }
}
