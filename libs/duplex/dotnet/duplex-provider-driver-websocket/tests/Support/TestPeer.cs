using System.Net;
using System.Net.WebSockets;

namespace Typeport.Duplex.Provider.Driver.WebSocket.Tests.Support;

internal static class TestPeer
{
    public static async Task<ClientWebSocket> DialAsync(TestHost host)
    {
        var socket = new ClientWebSocket();
        try
        {
            await socket.ConnectAsync(host.Destination, TestContext.Current.CancellationToken);
            return socket;
        }
        catch
        {
            socket.Dispose();
            throw;
        }
    }

    public static async Task<HttpStatusCode> DialRefusedAsync(
        Uri destination,
        string? origin = null
    )
    {
        using var socket = new ClientWebSocket();
        socket.Options.CollectHttpResponseDetails = true;
        if (origin != null)
            socket.Options.SetRequestHeader("Origin", origin);
        await Assert.ThrowsAsync<WebSocketException>(() =>
            socket.ConnectAsync(destination, TestContext.Current.CancellationToken)
        );
        return socket.HttpStatusCode;
    }

    // The upgrade can finish before the listener has posted the connection to the hub.
    public static async Task ReadListenAsync(ClientWebSocket socket)
    {
        var buffer = new byte[4096];
        var result = await socket
            .ReceiveAsync(buffer.AsMemory(), TestContext.Current.CancellationToken)
            .AsTask()
            .WaitAsync(TestHost.WaitLimit, TestContext.Current.CancellationToken);
        Assert.Equal(WebSocketMessageType.Binary, result.MessageType);
        Assert.True(result.EndOfMessage);
        Assert.True(result.Count > 0);
    }

    /// <summary>Reads up to the provider's Close frame and responds to it.</summary>
    public static async Task ReadCloseAsync(ClientWebSocket socket)
    {
        var buffer = new byte[4096];
        ValueWebSocketReceiveResult result;
        do result = await socket
            .ReceiveAsync(buffer.AsMemory(), TestContext.Current.CancellationToken)
            .AsTask()
            .WaitAsync(TestHost.WaitLimit, TestContext.Current.CancellationToken);
        while (result.MessageType != WebSocketMessageType.Close);
        await socket.CloseOutputAsync(
            WebSocketCloseStatus.NormalClosure,
            null,
            TestContext.Current.CancellationToken
        );
    }
}
