using Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Lifetime;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Lifetime.ServerSetup;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.TcpSetup;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Lifetime;

public class AcceptTests
{
    [Theory]
    [InlineData(EndKind.Disconnect)]
    [InlineData(EndKind.Abort)]
    [InlineData(EndKind.Dispose)]
    public void should_release_connections_ended_by_the_callback_on_a_manual_hub(EndKind kind)
    {
        var hub = new Hub();
        var ender = new ConnectionEnder(kind);
        using var server = StartServer(hub, ender.Accept);

        for (var count = 1; count <= 2; count++)
        {
            using var client = ConnectClient(server.Endpoint);
            RunUntil(hub, () => ender.ShutdownCount == count);
            Assert.True(IsClosedByServer(client));
        }

        Assert.True(ender.WaitForRelease());
        hub.RunReadyWork();
        Assert.Equal([ErrorCode.ConnectionLoss, ErrorCode.ConnectionLoss], ender.CloseReasons);
        Assert.Equal(2, ender.ShutdownCount);
        Assert.True(hub.StopAsync(() => { }).IsCompletedSuccessfully);
    }

    [Theory]
    [InlineData(EndKind.Disconnect)]
    [InlineData(EndKind.Abort)]
    [InlineData(EndKind.Dispose)]
    public async Task should_release_connections_ended_by_the_callback_on_a_dedicated_hub(
        EndKind kind
    )
    {
        var hub = new Hub();
        var ender = new ConnectionEnder(kind);
        using var server = StartServer(hub, ender.Accept);
        var thread = hub.Start();

        for (var count = 1; count <= 2; count++)
        {
            using var client = ConnectClient(server.Endpoint);
            Assert.True(IsClosedByServer(client));
            Assert.True(SpinWait.SpinUntil(() => ender.ShutdownCount == count, WaitLimit));
        }

        // Reports any failure of a callback on the hub.
        await hub.StopAsync(() => { }).WaitAsync(WaitLimit, TestContext.Current.CancellationToken);
        Assert.False(thread.IsAlive);
        Assert.True(ender.WaitForRelease());
        Assert.Equal([ErrorCode.ConnectionLoss, ErrorCode.ConnectionLoss], ender.CloseReasons);
        Assert.Equal(2, ender.ShutdownCount);
    }

    [Theory]
    [InlineData(EndKind.Disconnect)]
    [InlineData(EndKind.Abort)]
    [InlineData(EndKind.Dispose)]
    public void should_pass_on_a_failure_after_the_callback_ended_the_connection(EndKind kind)
    {
        var hub = new Hub();
        var failure = new InvalidOperationException("application");
        var ender = new ConnectionEnder(kind);
        using var server = StartServer(
            hub,
            (transport, driver) =>
            {
                ender.Accept(transport, driver);
                throw failure;
            }
        );
        using var client = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        Assert.Same(failure, Record.Exception(() => hub.RunReadyWork()));

        Assert.True(IsClosedByServer(client));
        Assert.Equal(1, ender.ShutdownCount);
        Assert.Single(ender.CloseReasons);
    }

    [Fact]
    public void should_pass_on_a_failed_callback_together_with_a_failed_shutdown_subscriber()
    {
        var hub = new Hub();
        var acceptFailure = new ApplicationException("accept");
        var shutdownFailure = new ApplicationException("shutdown");
        using var server = StartServer(
            hub,
            transport =>
            {
                transport.OnShutdown += () => throw shutdownFailure;
                throw acceptFailure;
            }
        );
        using var client = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        var error = Assert.Throws<AggregateException>(() => hub.RunReadyWork());

        Assert.Equal([acceptFailure, shutdownFailure], error.InnerExceptions);
        Assert.True(IsClosedByServer(client));
    }
}
