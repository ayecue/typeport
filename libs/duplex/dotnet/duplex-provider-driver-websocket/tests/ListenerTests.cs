using System.Net;
using System.Net.WebSockets;
using Typeport.Duplex.Client.Driver.WebSocket;
using Typeport.Duplex.IO.WebSocket;
using Typeport.Duplex.Provider.Driver.WebSocket.Tests.Support;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Provider.Driver.WebSocket.Tests.Support.TestPeer;

namespace Typeport.Duplex.Provider.Driver.WebSocket.Tests;

public class ListenerTests
{
    [Fact]
    public async Task should_serve_a_call()
    {
        await using var host = await TestHost.StartAsync();
        using var connection = await WebSocketConnector.ConnectAsync(
            host.Destination,
            cancellation: TestContext.Current.CancellationToken
        );
        PreparedTransport? owner = null;
        Task<long>? call = null;
        await host.RunAsync(() =>
        {
            owner = WebSocketConnector.Prepare(host.Hub, connection);
            var user = new UserChannel(owner.Transport, new UserRouter());
            owner.Start();
            call = user.AddAsync(new Add(2, 3), TestContext.Current.CancellationToken);
        });

        Assert.Equal(
            5,
            await call!.WaitAsync(TestHost.WaitLimit, TestContext.Current.CancellationToken)
        );

        await host.RunAsync(() => owner!.Dispose());
        Assert.Equal(ErrorCode.ConnectionLoss, host.TakeCloseReason());
        await connection.Completion.WaitAsync(
            TestHost.WaitLimit,
            TestContext.Current.CancellationToken
        );
    }

    [Theory]
    [InlineData("/other", null, HttpStatusCode.NotFound)]
    [InlineData(TestHost.Path, "https://evil.test", HttpStatusCode.Forbidden)]
    public async Task should_refuse_an_upgrade_by_policy(
        string path,
        string? origin,
        HttpStatusCode status
    )
    {
        await using var host = await TestHost.StartAsync();

        Assert.Equal(status, await DialRefusedAsync(new Uri(host.Destination, path), origin));
    }

    [Fact]
    public async Task should_accept_the_configured_origin()
    {
        await using var host = await TestHost.StartAsync();
        using var socket = new ClientWebSocket();
        socket.Options.SetRequestHeader("Origin", TestHost.Origin);

        await socket.ConnectAsync(host.Destination, TestContext.Current.CancellationToken);

        Assert.Equal(WebSocketState.Open, socket.State);
    }

    [Fact]
    public async Task should_require_an_upgrade()
    {
        await using var host = await TestHost.StartAsync();
        using var client = new HttpClient();

        using var response = await client.GetAsync(
            new Uri(host.Address, TestHost.Path),
            TestContext.Current.CancellationToken
        );

        Assert.Equal(HttpStatusCode.UpgradeRequired, response.StatusCode);
        Assert.Contains("websocket", response.Headers.Upgrade.Select(value => value.Name));
    }

    [Fact]
    public async Task should_reuse_the_slot_of_a_closed_connection()
    {
        await using var host = await TestHost.StartAsync(maxConnections: 1);
        using (var first = await DialAsync(host))
        {
            Assert.Equal(
                HttpStatusCode.ServiceUnavailable,
                await DialRefusedAsync(host.Destination)
            );
            await first.CloseAsync(
                WebSocketCloseStatus.NormalClosure,
                null,
                TestContext.Current.CancellationToken
            );
        }

        var limit = DateTime.UtcNow + TestHost.WaitLimit;
        while (true)
        {
            try
            {
                using var next = await DialAsync(host);
                return;
            }
            catch (WebSocketException) when (DateTime.UtcNow < limit)
            {
                await Task.Delay(10, TestContext.Current.CancellationToken);
            }
        }
    }

    [Fact]
    public async Task should_close_a_connection_whose_setup_fails_and_serve_the_next()
    {
        var count = 0;
        var failure = new ApplicationException("setup");
        await using var host = await TestHost.StartAsync(
            (transport, host) =>
            {
                if (++count == 1)
                    throw failure;
                TestHost.AttachAdder(transport, host);
            }
        );

        using var first = await DialAsync(host);
        await ReadCloseAsync(first);
        using var next = await DialAsync(host);
        await ReadListenAsync(next);

        Assert.Equal(2, count);
        Assert.Equal(WebSocketState.Open, next.State);
        Assert.Same(failure, await host.StopWithFailureAsync<ApplicationException>());
    }

    [Fact]
    public async Task should_report_a_failed_setup_together_with_a_failed_shutdown_subscriber()
    {
        var setupFailure = new ApplicationException("setup");
        var shutdownFailure = new ApplicationException("shutdown");
        await using var host = await TestHost.StartAsync(
            (transport, _) =>
            {
                transport.OnShutdown += () => throw shutdownFailure;
                throw setupFailure;
            }
        );

        using var socket = await DialAsync(host);
        await ReadCloseAsync(socket);

        var error = await host.StopWithFailureAsync<AggregateException>();
        Assert.Equal([setupFailure, shutdownFailure], error.InnerExceptions);
    }

    [Fact]
    public async Task should_end_a_transport_whose_message_exceeds_the_limit()
    {
        await using var host = await TestHost.StartAsync(limits: new WebSocketLimits(1024));
        using var socket = await DialAsync(host);

        await socket.SendAsync(
            new byte[1000],
            WebSocketMessageType.Binary,
            endOfMessage: false,
            TestContext.Current.CancellationToken
        );
        await socket.SendAsync(
            new byte[1000],
            WebSocketMessageType.Binary,
            endOfMessage: false,
            TestContext.Current.CancellationToken
        );

        Assert.Equal(ErrorCode.Overload, host.TakeCloseReason());
        await Assert.ThrowsAsync<WebSocketException>(() => ReadCloseAsync(socket));
    }

    [Fact]
    public async Task should_close_open_connections_and_refuse_others_after_disposal()
    {
        await using var host = await TestHost.StartAsync();
        using var socket = await DialAsync(host);
        await ReadListenAsync(socket);

        host.Listener.Dispose();

        Assert.Equal(ErrorCode.ClosedChannel, host.TakeCloseReason());
        await ReadCloseAsync(socket);
        Assert.Equal(HttpStatusCode.ServiceUnavailable, await DialRefusedAsync(host.Destination));
    }

    [Fact]
    public async Task should_close_open_connections_when_the_hub_stops()
    {
        await using var host = await TestHost.StartAsync();
        using var socket = await DialAsync(host);
        await ReadListenAsync(socket);

        await host
            .Hub.StopAsync(() => { })
            .WaitAsync(TestHost.WaitLimit, TestContext.Current.CancellationToken);

        await ReadCloseAsync(socket);
        Assert.Equal(HttpStatusCode.ServiceUnavailable, await DialRefusedAsync(host.Destination));
    }
}
