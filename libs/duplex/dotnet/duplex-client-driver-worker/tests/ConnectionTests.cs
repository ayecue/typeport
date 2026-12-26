using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Client.Driver.Worker.Tests;

public sealed class ConnectionTests
{
    [Fact]
    public void should_claim_the_host_before_start_and_release_it_on_early_disposal()
    {
        var host = new Hub();
        var child = new Hub();
        using var owner = ClientWorkerDriver.PrepareHost(host, out var port);
        var route = new EndpointRoute(owner.Transport, 1, Role.Client, Capabilities.Persistent);
        Assert.Equal("port", route.DriverName);
        Assert.Throws<InvalidOperationException>(() =>
            new EndpointRoute(owner.Transport, 1, Role.Provider, Capabilities.Persistent)
        );
        Assert.Throws<InvalidOperationException>(() => ClientWorkerDriver.Prepare(host, port));
        using var peer = ClientWorkerDriver.Prepare(child, port);
        Assert.Throws<InvalidOperationException>(() => ClientWorkerDriver.Prepare(new Hub(), port));
        peer.Start();
        child.RunReadyWork();
        Assert.Null(peer.Transport.EndReason);
        owner.Dispose();
        child.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, peer.Transport.EndReason);
    }

    [Fact]
    public void should_deliver_disconnect_to_an_idle_client()
    {
        var hub = new Hub();
        using var owner = ClientWorkerDriver.PrepareHost(hub, out var port);
        owner.Start();
        port.Dispose();
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, owner.Transport.EndReason);
    }
}
