using Typeport.Duplex.IO.WebSocket.Tests.Support;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.IO.WebSocket.Tests.Support.ConnectionSetup;
using Add = Typeport.Duplex.TestSupport.Calculator.Client.Add;

namespace Typeport.Duplex.IO.WebSocket.Tests;

public class ConnectionTests
{
    [Fact]
    public void should_adopt_an_open_socket_once()
    {
        var socket = new FakeSocket();
        _ = new WebSocketConnection(socket);

        Assert.Throws<InvalidOperationException>(() => new WebSocketConnection(socket));

        var closed = new FakeSocket();
        closed.Abort();
        Assert.Throws<ArgumentException>(() => new WebSocketConnection(closed));
        Assert.False(closed.IsDisposed);
    }

    [Fact]
    public void should_keep_the_connection_after_invalid_arguments()
    {
        var hub = new Hub();
        var socket = new FakeSocket();
        var connection = new WebSocketConnection(socket);

        Assert.Throws<ArgumentException>(() => connection.Prepare(hub, []));
        Assert.Throws<ArgumentException>(() =>
            connection.Prepare(hub, [ClientRole, new WebSocketAttachment(DriverRoles.Client)])
        );
        Exception? failure = null;
        var thread = new Thread(() =>
            failure = Record.Exception(() => connection.Prepare(hub, [ClientRole]))
        );
        thread.Start();
        thread.Join();
        Assert.IsType<InvalidOperationException>(failure);

        using var owner = connection.Prepare(hub, [ClientRole]);
        Assert.Throws<InvalidOperationException>(() => connection.Prepare(hub, [ClientRole]));
        connection.Dispose();
        Assert.Equal(0, socket.CloseCount);
        Assert.Equal(0, socket.ReceiveCount);
    }

    [Theory]
    [InlineData(DriverRoles.None)]
    [InlineData(DriverRoles.Client | DriverRoles.Provider)]
    public void should_accept_only_a_single_role(DriverRoles role) =>
        Assert.Throws<ArgumentOutOfRangeException>(() => new WebSocketAttachment(role));

    [Theory]
    [InlineData(0, 1)]
    [InlineData(int.MaxValue, 1)]
    [InlineData(1, 0)]
    public void should_reject_unusable_limits(int maxBatchBytes, int maxPendingBytes) =>
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            new WebSocketLimits(maxBatchBytes, maxPendingBytes)
        );

    [Fact]
    public async Task should_close_an_unused_connection()
    {
        var hub = new Hub();
        var socket = new FakeSocket();
        var connection = new WebSocketConnection(socket);
        socket.AddClose();

        connection.Dispose();

        await connection.Completion.WaitAsync(
            DriverSetup.WaitLimit,
            TestContext.Current.CancellationToken
        );
        Assert.True(socket.IsDisposed);
        Assert.Throws<InvalidOperationException>(() => connection.Prepare(hub, [ClientRole]));
    }

    [Fact]
    public void should_release_the_socket_when_an_unstarted_owner_is_disposed()
    {
        var hub = new Hub();
        var socket = new FakeSocket();
        socket.AddClose();
        var owner = new WebSocketConnection(socket).Prepare(hub, [ClientRole]);

        owner.Dispose();

        DriverSetup.RunUntil(hub, () => socket.IsDisposed);
        Assert.Equal(1, socket.CloseCount);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_carry_both_roles_in_both_directions(bool isSecure)
    {
        var hub = new Hub();
        var pair = Task.Run(() => SocketPair.ConnectAsync(TestContext.Current.CancellationToken));
        DriverSetup.RunUntil(hub, () => pair.IsCompleted);
#pragma warning disable xUnit1031 // The hub belongs to this thread and the task has completed.
        var (clientSocket, serverSocket) = pair.Result;
#pragma warning restore xUnit1031
        var first = new WebSocketConnection(clientSocket);
        var second = new WebSocketConnection(serverSocket);
        var owners = new[]
        {
            first.Prepare(
                hub,
                [ClientRole, ProviderRole],
                security: isSecure
                    ? CreateSecurity(Typeport.Duplex.Security.SecurityRole.Initiator)
                    : null
            ),
            second.Prepare(
                hub,
                [ClientRole, ProviderRole],
                security: isSecure
                    ? CreateSecurity(Typeport.Duplex.Security.SecurityRole.Responder)
                    : null
            ),
        };
        var users = owners
            .Select(owner =>
            {
                _ = new CalculatorChannel(owner.Transport, new Adder());
                return new UserChannel(owner.Transport, new UserRouter());
            })
            .ToArray();
        foreach (var owner in owners)
            owner.Start();

        var calls = users
            .Select(
                (user, index) =>
                    user.AddAsync(new Add(index, 10), TestContext.Current.CancellationToken)
            )
            .ToArray();

        DriverSetup.RunUntil(hub, () => calls.All(call => call.IsCompleted));
#pragma warning disable xUnit1031
        Assert.Equal([10L, 11L], calls.Select(call => call.Result));
#pragma warning restore xUnit1031
        owners[0].Dispose();
        DriverSetup.RunUntil(
            hub,
            () => first.Completion.IsCompleted && second.Completion.IsCompleted
        );
        // The end is posted before the socket is released, but can miss the hub's last turn.
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, owners[1].Transport.EndReason);
        owners[1].Dispose();
    }
}
