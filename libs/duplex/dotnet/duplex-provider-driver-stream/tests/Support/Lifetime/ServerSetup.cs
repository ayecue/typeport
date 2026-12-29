using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.IO.Stream;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.TcpSetup;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Lifetime;

internal static class ServerSetup
{
    internal const int MaxPendingClients = 16;

    internal static TcpServer StartServer(
        Hub hub,
        Action<Transport> accept,
        ITransportSecurity? security = null
    )
    {
        var endpoint = new IPEndPoint(IPAddress.Loopback, 0);
        var server = new TcpServer(hub, endpoint, accept, security);
        server.Start();
        return server;
    }

    internal static TcpServer StartServer(Hub hub, Action<Transport, StreamDriver> accept)
    {
        var server = new TcpServer(hub, new IPEndPoint(IPAddress.Loopback, 0), accept);
        server.Start();
        return server;
    }

    internal static IPEndPoint ReserveEndpoint()
    {
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        return (IPEndPoint)listener.LocalEndpoint;
    }

    internal static void RunUntil(Hub hub, Func<bool> isComplete) =>
        Assert.True(
            SpinWait.SpinUntil(
                () =>
                {
                    hub.RunReadyWork();
                    return isComplete();
                },
                WaitLimit
            )
        );
}
