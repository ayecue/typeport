using Typeport.Duplex.Client.Driver.Worker.Tests.Support;
using Typeport.Duplex.Integration;
using Typeport.Duplex.IO.Worker;

namespace Typeport.Duplex.Client.Driver.Worker.Tests;

public sealed class PrepareBoundaryTests
{
    [Fact]
    public void should_expose_client_role_attachment()
    {
        Assert.Equal(DriverRoles.Client, ClientWorkerDriver.Attachment.Role);
        Assert.Same(ClientWorkerDriver.Attachment, ClientWorkerDriver.Attachment);
    }

    [Fact]
    public void should_freeze_client_role_on_both_host_and_attached_port()
    {
        var host = new Hub();
        var child = new Hub();
        using var owner = ClientWorkerDriver.PrepareHost(host, out var port);
        using var peer = ClientWorkerDriver.Prepare(child, port);

        foreach (var transport in new[] { owner.Transport, peer.Transport })
        {
            var clientRoute = new EndpointRoute(transport, 1, Role.Client, Capabilities.Persistent);
            Assert.Equal("port", clientRoute.DriverName);
            Assert.Throws<InvalidOperationException>(() =>
                new EndpointRoute(transport, 2, Role.Provider, Capabilities.Persistent)
            );
        }
    }

    [Theory]
    [InlineData(0)]
    [InlineData(-1)]
    [InlineData(int.MinValue)]
    public void should_reject_nonpositive_record_limit_and_clear_out_port(int limit)
    {
        var hub = new Hub();
        WorkerPort? orphan = null;

        var error = Assert.Throws<ArgumentOutOfRangeException>(() =>
            ClientWorkerDriver.PrepareHost(hub, out orphan, limit)
        );

        Assert.Equal("maxRecordBytes", error.ParamName);
        Assert.Null(orphan);
        using var owner = ClientWorkerDriver.PrepareHost(hub, out var port, maxRecordBytes: 1);
        Assert.NotNull(port);
        Assert.Null(owner.Transport.EndReason);
    }

    [Fact]
    public void should_expose_default_record_limit_constant()
    {
        Assert.Equal(16 * 1024 * 1024, WorkerPort.DefaultRecordLimit);

        using var owner = ClientWorkerDriver.PrepareHost(new Hub(), out var port);
        Assert.NotNull(port);
        Assert.Null(owner.Transport.EndReason);
    }

    [Fact]
    public void should_reject_binding_peer_to_same_hub_without_claiming_it()
    {
        var hub = new Hub();
        using var owner = ClientWorkerDriver.PrepareHost(hub, out var port);

        Assert.Throws<InvalidOperationException>(() => ClientWorkerDriver.Prepare(hub, port));

        Assert.Null(owner.Transport.EndReason);
        using var peer = ClientWorkerDriver.Prepare(new Hub(), port);
        Assert.Null(peer.Transport.EndReason);
    }

    [Fact]
    public void should_reject_prepare_on_disposed_unclaimed_port()
    {
        var (first, second) = WorkerPort.CreatePair();
        using var unclaimedPort = second;
        first.Dispose();

        Assert.Throws<ObjectDisposedException>(() => ClientWorkerDriver.Prepare(new Hub(), first));
        Assert.Throws<ObjectDisposedException>(() => ClientWorkerDriver.Prepare(new Hub(), second));
    }

    [Fact]
    public void should_allow_later_bind_after_prepare_on_stopped_hub()
    {
        var (first, second) = WorkerPort.CreatePair();
        using var ownerPort = first;
        using var peerPort = second;
        var stoppedHub = new Hub();
        stoppedHub.Stop();

        Assert.Throws<InvalidOperationException>(() =>
            ClientWorkerDriver.Prepare(stoppedHub, peerPort)
        );

        using var owner = ClientWorkerDriver.Prepare(new Hub(), ownerPort);
        using var peer = ClientWorkerDriver.Prepare(new Hub(), peerPort);
        Assert.Null(owner.Transport.EndReason);
        Assert.Null(peer.Transport.EndReason);
    }

    [Fact]
    public void should_close_peer_port_when_host_prepare_fails_on_stopped_hub()
    {
        var stoppedHub = new Hub();
        stoppedHub.Stop();
        WorkerPort? orphan = null;

        Assert.Throws<InvalidOperationException>(() =>
            ClientWorkerDriver.PrepareHost(stoppedHub, out orphan)
        );

        Assert.NotNull(orphan);
        Assert.Throws<ObjectDisposedException>(() =>
            orphan.Bind(new Hub(), ClientWorkerDriver.Attachment)
        );
        orphan.Dispose();
    }

    [Fact]
    public void should_throw_argument_null_exception_for_null_hub_on_prepare_and_host()
    {
        var (first, second) = WorkerPort.CreatePair();
        using var firstPort = first;
        using var secondPort = second;

        Assert.Throws<ArgumentNullException>(() => ClientWorkerDriver.Prepare(null!, firstPort));
        Assert.Throws<ArgumentNullException>(() => ClientWorkerDriver.PrepareHost(null!, out _));
    }

    [Fact]
    public void should_forward_options_and_security_to_transport()
    {
        var factory = new SinkFactoryProbe();
        var security = new SecurityProbe();
        var options = new TransportOptions(events: factory);
        var host = new Hub();
        var child = new Hub();

        using var owner = ClientWorkerDriver.PrepareHost(
            host,
            out var port,
            options: options,
            security: security
        );
        using var peer = ClientWorkerDriver.Prepare(
            child,
            port,
            options: options,
            security: security
        );

        var instances = factory.Instances;
        Assert.Equal(2, instances.Count);
        Assert.Same(instances[0], ((IObservedTransport)owner.Transport).Events);
        Assert.Same(instances[1], ((IObservedTransport)peer.Transport).Events);
        Assert.Equal(2, security.Cores.Count);
        Assert.All(security.Cores, core => Assert.Equal(1, core));

        using var plainHubTransport = ClientWorkerDriver.PrepareHost(new Hub(), out _);
        Assert.Null(((IObservedTransport)plainHubTransport.Transport).Events);
    }
}
