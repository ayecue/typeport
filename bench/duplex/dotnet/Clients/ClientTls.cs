using System.Net.Sockets;
using Typeport.Duplex.TestSupport.Drivers;

namespace Typeport.Duplex.Bench.Clients;

internal static class ClientTls
{
    public static bool IsEnabled => TestTls.IsEnabled;

    public static int Listen(Hub hub, Action<Transport> accept) => TestTls.Listen(hub, accept);

    public static System.IO.Stream Connect(NetworkStream socket) => TestTls.Connect(socket);
}
