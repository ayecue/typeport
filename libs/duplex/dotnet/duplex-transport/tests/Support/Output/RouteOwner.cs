using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests;

internal sealed class RouteOwner(EndpointRoute route) : IEndpoint
{
    public bool IsClosed => false;

    public bool HasPendingPeerClose => false;

    public void Start(ErrorCode? failure) => Assert.Null(failure);

    public void Receive(InboundSlice slice) => Assert.Fail("Unexpected input");

    public void HandleDisconnect() => route.Detach();

    public void Close(ErrorCode reason) => route.Detach();
}
