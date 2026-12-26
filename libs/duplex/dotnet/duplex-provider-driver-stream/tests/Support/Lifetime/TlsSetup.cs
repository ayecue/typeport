using System.Net;
using System.Net.Security;
using System.Net.Sockets;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Lifetime;

internal static class TlsSetup
{
    internal static void Stop(Hub hub, bool isImmediate)
    {
        if (isImmediate)
            Assert.True(hub.StopAsync(() => { }).IsCompletedSuccessfully);
        else
            hub.Stop();
    }

    internal static TcpClient ConnectClient(int port) =>
        TcpSetup.ConnectClient(new IPEndPoint(IPAddress.Loopback, port));

    internal static SslStream Authenticate(TcpClient client)
    {
        // The certificate is self-signed.
        var stream = new SslStream(client.GetStream(), false, (_, _, _, _) => true);
        stream.AuthenticateAsClient("localhost");
        return stream;
    }

    internal static bool IsClosed(SslStream stream)
    {
        try
        {
            return stream.Read(new byte[1]) == 0;
        }
        catch (IOException error) when (error.InnerException is SocketException socketError)
        {
            return socketError.SocketErrorCode == SocketError.ConnectionReset;
        }
        catch (IOException)
        {
            // The peer closed the connection without the end that TLS requires.
            return true;
        }
    }
}
