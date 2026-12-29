using System.Net;
using System.Net.Sockets;
using System.Net.WebSockets;
using Socket = System.Net.WebSockets.WebSocket;

namespace Typeport.Duplex.IO.WebSocket.Tests.Support;

internal static class SocketPair
{
    /// <summary>Connects two sockets of the runtime over TCP, as after an upgrade.</summary>
    public static async Task<(Socket Client, Socket Server)> ConnectAsync(
        CancellationToken cancellation
    )
    {
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var client = new TcpClient();
        await client.ConnectAsync((IPEndPoint)listener.LocalEndpoint, cancellation);
        var server = await listener.AcceptTcpClientAsync(cancellation);
        return (Create(client, isServer: false), Create(server, isServer: true));
    }

    private static Socket Create(TcpClient client, bool isServer) =>
        Socket.CreateFromStream(
            client.GetStream(),
            new WebSocketCreationOptions { IsServer = isServer }
        );
}
