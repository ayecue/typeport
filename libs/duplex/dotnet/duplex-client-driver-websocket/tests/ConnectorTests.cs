using System.Net;
using System.Net.Sockets;
using System.Net.WebSockets;
using Microsoft.AspNetCore.Builder;
using Typeport.Duplex.Client.Driver.WebSocket.Tests.Support;
using Typeport.Duplex.IO.WebSocket;
using Typeport.Duplex.Provider.Driver.WebSocket;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Add = Typeport.Duplex.TestSupport.Calculator.Client.Add;

namespace Typeport.Duplex.Client.Driver.WebSocket.Tests;

public class ConnectorTests
{
    [Fact]
    public async Task should_call_a_provider_on_an_adopted_socket()
    {
        var hub = new Hub();
        hub.Start();
        await using var server = await TestServer.StartAsync(async context =>
        {
            var socket = await context.WebSockets.AcceptWebSocketAsync();
            var accepted = new WebSocketConnection(socket);
            hub.Post(() =>
            {
                var owner = WebSocketProvider.Prepare(hub, accepted);
                _ = new CalculatorChannel(owner.Transport, new Adder());
                owner.Start();
            });
            await accepted.Completion;
        });
        var connection = await WebSocketConnector.ConnectAsync(
            TestServer.GetDestination(server),
            cancellation: TestContext.Current.CancellationToken
        );
        var result = new TaskCompletionSource<Task<long>>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        hub.Post(() =>
        {
            var owner = WebSocketConnector.Prepare(hub, connection);
            var user = new UserChannel(owner.Transport, new UserRouter());
            owner.Start();
            result.SetResult(user.AddAsync(new Add(2, 3), TestContext.Current.CancellationToken));
        });

        var call = await result.Task.WaitAsync(
            TestServer.WaitLimit,
            TestContext.Current.CancellationToken
        );
        Assert.Equal(
            5,
            await call.WaitAsync(TestServer.WaitLimit, TestContext.Current.CancellationToken)
        );

        await hub.StopAsync(() => { })
            .WaitAsync(TestServer.WaitLimit, TestContext.Current.CancellationToken);
        await connection.Completion.WaitAsync(
            TestServer.WaitLimit,
            TestContext.Current.CancellationToken
        );
    }

    [Fact]
    public async Task should_apply_the_configuration_and_close_an_unused_connection()
    {
        const string HeaderName = "X-Ticket";
        string? ticket = null;
        WebSocketMessageType? received = null;
        await using var server = await TestServer.StartAsync(async context =>
        {
            ticket = context.Request.Headers[HeaderName];
            using var socket = await context.WebSockets.AcceptWebSocketAsync();
            var result = await socket.ReceiveAsync(
                new byte[1].AsMemory(),
                TestContext.Current.CancellationToken
            );
            received = result.MessageType;
            await socket.CloseOutputAsync(
                WebSocketCloseStatus.NormalClosure,
                null,
                TestContext.Current.CancellationToken
            );
        });
        var options = new WebSocketClientOptions(
            new WebSocketLimits(10, 20),
            socket => socket.SetRequestHeader(HeaderName, "a")
        );

        var connection = await WebSocketConnector.ConnectAsync(
            TestServer.GetDestination(server),
            options,
            TestContext.Current.CancellationToken
        );
        connection.Dispose();

        await connection.Completion.WaitAsync(
            TestServer.WaitLimit,
            TestContext.Current.CancellationToken
        );
        Assert.Equal("a", ticket);
        Assert.Equal(WebSocketMessageType.Close, received);
        Assert.Equal(10, connection.Limits.MaxBatchBytes);
    }

    [Fact]
    public async Task should_fail_a_refused_upgrade()
    {
        await using var server = await TestServer.StartAsync(context =>
        {
            context.Response.StatusCode = (int)HttpStatusCode.Forbidden;
            return Task.CompletedTask;
        });

        await Assert.ThrowsAsync<WebSocketException>(() =>
            WebSocketConnector.ConnectAsync(
                TestServer.GetDestination(server),
                cancellation: TestContext.Current.CancellationToken
            )
        );
    }

    [Fact]
    public async Task should_cancel_a_dial_that_gets_no_response()
    {
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        using var source = CancellationTokenSource.CreateLinkedTokenSource(
            TestContext.Current.CancellationToken
        );
        var dial = WebSocketConnector.ConnectAsync(
            new Uri($"ws://{listener.LocalEndpoint}"),
            cancellation: source.Token
        );
        using var deadline = CancellationTokenSource.CreateLinkedTokenSource(
            TestContext.Current.CancellationToken
        );
        deadline.CancelAfter(TestServer.WaitLimit);
        using var accepted = await listener.AcceptTcpClientAsync(deadline.Token);
        var stream = accepted.GetStream();
        var buffer = new byte[1024];
        // TCP acceptance alone can leave an unused pooled connection when the dial is canceled.
        Assert.True(await stream.ReadAsync(buffer, deadline.Token) > 0);

        source.Cancel();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            dial.WaitAsync(TestServer.WaitLimit, TestContext.Current.CancellationToken)
        );
        try
        {
            while (await stream.ReadAsync(buffer, deadline.Token) > 0) { }
        }
        catch (IOException)
        {
            // A reset also shows that the client released its socket.
        }
    }

    [Fact]
    public async Task should_not_configure_a_canceled_dial()
    {
        var isConfigured = false;

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            WebSocketConnector.ConnectAsync(
                new Uri("ws://localhost"),
                new WebSocketClientOptions(configure: _ => isConfigured = true),
                new CancellationToken(canceled: true)
            )
        );

        Assert.False(isConfigured);
    }

    [Theory]
    [InlineData("http://localhost")]
    [InlineData("ws://user:secret@localhost")]
    [InlineData("ws://localhost#a")]
    [InlineData("/duplex")]
    public void should_reject_an_unusable_destination(string destination)
    {
        var error = Assert.Throws<ArgumentException>(() =>
        {
            _ = WebSocketConnector.ConnectAsync(
                new Uri(destination, UriKind.RelativeOrAbsolute),
                cancellation: TestContext.Current.CancellationToken
            );
        });

        Assert.DoesNotContain("secret", error.Message);
    }
}
