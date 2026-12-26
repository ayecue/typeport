using Typeport.Duplex.IO.Stream;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Lifetime.ServerSetup;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.TcpSetup;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Lifetime;

public class TcpServerTests
{
    [Fact]
    public async Task should_report_a_failed_accept_and_serve_the_next_client_on_a_dedicated_hub()
    {
        var hub = new Hub();
        var failure = new ApplicationException("accept");
        var count = 0;
        using var accepted = new ManualResetEventSlim();
        using var server = StartServer(
            hub,
            transport =>
            {
                if (++count == 1)
                    throw failure;
                accepted.Set();
            }
        );
        var thread = hub.Start();
        Task stop;
        try
        {
            using var first = ConnectClient(server.Endpoint);
            Assert.True(IsClosedByServer(first));
            using var next = ConnectClient(server.Endpoint);
            Assert.True(accepted.Wait(WaitLimit, TestContext.Current.CancellationToken));
        }
        finally
        {
            server.Dispose();
            stop = hub.StopAsync(() => { });
        }
        var error = await Assert.ThrowsAsync<ApplicationException>(() =>
            stop.WaitAsync(WaitLimit, TestContext.Current.CancellationToken)
        );
        Assert.Same(failure, error);
        Assert.False(thread.IsAlive);
        Assert.Equal(2, count);
    }

    [Fact]
    public void should_close_a_client_accepted_before_disposal_without_calling_back()
    {
        var hub = new Hub();
        var acceptedCount = 0;
        var server = StartServer(hub, _ => acceptedCount++);
        using var client = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        server.Dispose();

        Assert.True(IsClosedByServer(client));
        hub.RunReadyWork();
        Assert.Equal(0, acceptedCount);
    }

    [Fact]
    public void should_close_the_client_if_the_callback_throws_and_keep_accepting()
    {
        var hub = new Hub();
        Transport? failedTransport = null;
        var acceptedCount = 0;
        using var server = StartServer(
            hub,
            transport =>
            {
                if (failedTransport != null)
                {
                    acceptedCount++;
                    return;
                }
                failedTransport = transport;
                throw new ApplicationException("setup");
            }
        );
        using var client = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        var error = Assert.Throws<ApplicationException>(() => hub.RunReadyWork());

        Assert.Equal("setup", error.Message);
        Assert.True(IsClosedByServer(client));
        hub.RunReadyWork();
        Assert.NotNull(failedTransport!.EndReason);
        using var nextClient = ConnectClient(server.Endpoint);
        RunUntil(hub, () => acceptedCount == 1);
    }

    [Theory]
    [InlineData(typeof(InvalidOperationException))]
    [InlineData(typeof(ApplicationException))]
    public void should_close_the_client_and_pass_on_a_security_failure(Type errorType)
    {
        var hub = new Hub();
        var error = (Exception)Activator.CreateInstance(errorType)!;
        using var server = StartServer(hub, _ => { }, new FailingSecurity(error));
        using var client = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        Assert.Same(error, Record.Exception(() => hub.RunReadyWork()));
        Assert.True(IsClosedByServer(client));
    }

    [Fact]
    public void should_keep_an_accepted_driver_after_disposal_in_the_callback()
    {
        var hub = new Hub();
        TcpServer? server = null;
        Transport? acceptedTransport = null;
        StreamDriver? acceptedDriver = null;
        server = StartServer(
            hub,
            (transport, driver) =>
            {
                server!.Dispose();
                acceptedTransport = transport;
                acceptedDriver = driver;
            }
        );
        using var client = ConnectClient(server.Endpoint);

        RunUntil(hub, () => acceptedTransport != null);
        OpenChannel(acceptedTransport!);
        hub.RunReadyWork();

        Assert.Equal(["Listen"], TestFrames.Decode(ReadBatch(client.GetStream())).Frames);
        acceptedDriver!.Dispose();
    }

    [Fact]
    public void should_bound_the_clients_that_wait_for_the_hub()
    {
        var hub = new Hub();
        var drivers = new List<StreamDriver>();
        using var server = StartServer(hub, (_, driver) => drivers.Add(driver));
        var clients = Enumerable
            .Range(0, MaxPendingClients + 4)
            .Select(_ => ConnectClient(server.Endpoint))
            .ToList();
        Thread.Sleep(SettleTime);

        hub.RunReadyWork(MaxPendingClients, TimeSpan.MaxValue);
        Assert.Equal(MaxPendingClients, drivers.Count);
        RunUntil(hub, () => drivers.Count == clients.Count);

        drivers.ForEach(driver => driver.Dispose());
        clients.ForEach(client => client.Dispose());
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_close_the_listener_and_its_clients_with_a_manual_hub(bool isImmediate)
    {
        var hub = new Hub();
        var acceptedCount = 0;
        var server = StartServer(hub, _ => acceptedCount++);
        var endpoint = server.Endpoint;
        var clients = Enumerable
            .Range(0, MaxPendingClients + 4)
            .Select(_ => ConnectClient(server.Endpoint))
            .ToList();
        Thread.Sleep(SettleTime);

        if (isImmediate)
            Assert.True(hub.StopAsync(() => { }).IsCompletedSuccessfully);
        else
            hub.Stop();

        clients.ForEach(client => Assert.True(IsClosedByServer(client)));
        AssertUnbound(endpoint);
        hub.RunReadyWork();
        Assert.Equal(0, acceptedCount);
        clients.ForEach(client => client.Dispose());
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public async Task should_not_open_queued_clients_while_a_dedicated_hub_stops(
        bool isSecure,
        bool isInitiator
    )
    {
        var hub = new Hub();
        var acceptedCount = 0;
        using var release = new ManualResetEventSlim();
        hub.Post(() => release.Wait(WaitLimit));
        var security = isSecure ? new RecordSecurity(isInitiator) : null;
        var server = StartServer(
            hub,
            transport =>
            {
                acceptedCount++;
                OpenChannel(transport);
            },
            security
        );
        var endpoint = server.Endpoint;
        hub.Start();
        using var first = ConnectClient(server.Endpoint);
        using var second = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        var stop = hub.StopAsync(() => { });
        release.Set();

        await stop.WaitAsync(WaitLimit, TestContext.Current.CancellationToken);
        Assert.True(IsClosedByServer(first));
        Assert.True(IsClosedByServer(second));
        AssertUnbound(endpoint);
        Assert.Equal(0, acceptedCount);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_close_a_client_whose_security_stops_the_hub(bool isInitiator)
    {
        var hub = new Hub();
        var acceptedCount = 0;
        var security = new RecordSecurity(isInitiator) { OnCreate = hub.Stop };
        using var server = StartServer(hub, _ => acceptedCount++, security);
        using var client = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        hub.RunReadyWork();

        Assert.True(IsClosedByServer(client));
        Assert.Equal(0, acceptedCount);
    }

    [Fact]
    public void should_close_a_client_whose_security_disposes_the_server()
    {
        var hub = new Hub();
        TcpServer? server = null;
        var acceptedCount = 0;
        var security = new RecordSecurity { OnCreate = () => server!.Dispose() };
        server = StartServer(hub, _ => acceptedCount++, security);
        using var client = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        hub.RunReadyWork();

        Assert.True(IsClosedByServer(client));
        Assert.Equal(0, acceptedCount);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_pass_on_a_failure_after_a_stop(bool fromSecurity)
    {
        var hub = new Hub();
        var failure = new InvalidOperationException("application");
        void Fail()
        {
            hub.Stop();
            throw failure;
        }
        using var server = StartServer(
            hub,
            _ => Fail(),
            fromSecurity ? new RecordSecurity { OnCreate = Fail } : null
        );
        using var client = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        Assert.Same(failure, Record.Exception(() => hub.RunReadyWork()));
        Assert.True(IsClosedByServer(client));
    }

    [Fact]
    public void should_close_a_client_whose_channel_the_stopping_hub_refuses()
    {
        var hub = new Hub();
        Transport? refusedTransport = null;
        using var server = StartServer(
            hub,
            transport =>
            {
                refusedTransport = transport;
                hub.Stop();
                OpenChannel(transport);
            }
        );
        using var client = ConnectClient(server.Endpoint);
        Thread.Sleep(SettleTime);

        hub.RunReadyWork();

        Assert.NotNull(refusedTransport!.EndReason);
        Assert.True(IsClosedByServer(client));
    }

    [Fact]
    public void should_not_end_accepted_drivers_after_disposal()
    {
        var hub = new Hub();
        Transport? acceptedTransport = null;
        StreamDriver? acceptedDriver = null;
        var server = StartServer(
            hub,
            (transport, driver) =>
            {
                acceptedTransport = transport;
                acceptedDriver = driver;
            }
        );
        using var client = ConnectClient(server.Endpoint);
        RunUntil(hub, () => acceptedTransport != null);

        server.Dispose();
        hub.RunReadyWork();
        Assert.Null(acceptedTransport!.EndReason);

        ErrorCode? reason = null;
        var stop = hub.StopAsync(() =>
        {
            acceptedDriver!.Abort();
            reason = acceptedTransport.EndReason;
        });
        Assert.True(stop.IsCompletedSuccessfully);
        Assert.Equal(ErrorCode.ConnectionLoss, reason);
        Assert.True(IsClosedByServer(client));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_not_listen_after_its_end(bool isHubStopped)
    {
        var hub = new Hub();
        var endpoint = ReserveEndpoint();
        var server = new TcpServer(hub, endpoint, _ => { });
        if (isHubStopped)
            hub.Stop();
        else
            server.Dispose();

        server.Start();

        AssertUnbound(endpoint);
    }

    [Fact]
    public void should_not_listen_on_a_stopped_hub()
    {
        var hub = new Hub();
        hub.Stop();
        hub.RunReadyWork();
        var endpoint = ReserveEndpoint();

        new TcpServer(hub, endpoint, _ => { }).Start();

        AssertUnbound(endpoint);
    }
}
