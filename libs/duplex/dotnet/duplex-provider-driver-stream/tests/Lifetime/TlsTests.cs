using System.Net;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Lifetime.TlsSetup;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.TcpSetup;
using ClientTls = Typeport.Duplex.TestSupport.Drivers.TestTls;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Lifetime;

/// <summary>Covers the TLS listener of the benchmark, which creates its certificate in memory.</summary>
public class TlsTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_close_a_silent_client_with_its_hub(bool isImmediate)
    {
        var hub = new Hub();
        var port = ClientTls.Listen(hub, _ => Assert.Fail("accepted"));
        using var silent = ConnectClient(port);
        using var second = ConnectClient(port);
        Thread.Sleep(SettleTime);

        Stop(hub, isImmediate);

        Assert.True(IsClosedByServer(silent));
        Assert.True(IsClosedByServer(second));
        AssertUnbound(new IPEndPoint(IPAddress.Loopback, port));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_close_the_authenticated_clients_with_a_manual_hub(bool isImmediate)
    {
        var hub = new Hub();
        var acceptedCount = 0;
        var port = ClientTls.Listen(hub, _ => acceptedCount++);
        using var first = ConnectClient(port);
        using var firstStream = Authenticate(first);
        using var second = ConnectClient(port);
        using var secondStream = Authenticate(second);
        Thread.Sleep(SettleTime);

        Stop(hub, isImmediate);

        Assert.True(IsClosed(firstStream));
        Assert.True(IsClosed(secondStream));
        hub.RunReadyWork();
        Assert.Equal(0, acceptedCount);
    }

    [Fact]
    public async Task should_not_open_queued_clients_while_a_dedicated_hub_stops()
    {
        var hub = new Hub();
        var acceptedCount = 0;
        using var release = new ManualResetEventSlim();
        hub.Post(() => release.Wait(WaitLimit));
        hub.Start();
        var port = ClientTls.Listen(
            hub,
            transport =>
            {
                acceptedCount++;
                OpenChannel(transport);
            }
        );
        using var client = ConnectClient(port);
        using var stream = Authenticate(client);
        Thread.Sleep(SettleTime);

        var stop = hub.StopAsync(() => { });
        release.Set();

        await stop.WaitAsync(WaitLimit, TestContext.Current.CancellationToken);
        Assert.True(IsClosed(stream));
        Assert.Equal(0, acceptedCount);
    }

    [Fact]
    public void should_close_a_client_whose_channel_the_stopping_hub_refuses()
    {
        var hub = new Hub();
        var port = ClientTls.Listen(
            hub,
            transport =>
            {
                hub.Stop();
                OpenChannel(transport);
            }
        );
        using var client = ConnectClient(port);
        using var stream = Authenticate(client);
        Thread.Sleep(SettleTime);

        hub.RunReadyWork();

        Assert.True(IsClosed(stream));
    }

    [Fact]
    public async Task should_report_a_failed_accept_and_serve_the_next_client()
    {
        var hub = new Hub();
        var failure = new InvalidOperationException("accept");
        var count = 0;
        using var acceptSignal = new ManualResetEventSlim();
        hub.Start();
        var port = ClientTls.Listen(
            hub,
            transport =>
            {
                if (++count == 1)
                    throw failure;
                OpenChannel(transport);
                acceptSignal.Set();
            }
        );
        using var invalid = ConnectClient(port);
        invalid.Client.Send(new byte[64]);
        Assert.True(IsClosedByServer(invalid));
        using var first = ConnectClient(port);
        using var firstStream = Authenticate(first);
        Assert.True(IsClosed(firstStream));
        using var next = ConnectClient(port);
        using var nextStream = Authenticate(next);
        Assert.True(acceptSignal.Wait(WaitLimit, TestContext.Current.CancellationToken));
        Assert.NotEqual(0, nextStream.Read(new byte[1]));

        var error = await Assert.ThrowsAsync<InvalidOperationException>(() =>
            hub.StopAsync(() => { }).WaitAsync(WaitLimit, TestContext.Current.CancellationToken)
        );

        Assert.Same(failure, error);
        Assert.Equal(2, count);
    }

    [Fact]
    public void should_not_listen_on_a_stopped_hub()
    {
        var hub = new Hub();
        hub.Stop();
        hub.RunReadyWork();

        var port = ClientTls.Listen(hub, _ => Assert.Fail("accepted"));

        AssertUnbound(new IPEndPoint(IPAddress.Loopback, port));
    }
}
