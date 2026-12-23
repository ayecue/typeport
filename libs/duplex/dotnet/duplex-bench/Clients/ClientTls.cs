using System.Net;
using System.Net.Security;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using Typeport.Duplex.Driver.Stream;

namespace Typeport.Duplex.Bench.Clients;

internal static class ClientTls
{
    private const string Host = "localhost";

    public static bool IsEnabled => Environment.GetEnvironmentVariable("ENCRYPTION") == "tls";

    public static int Listen(Hub hub, Action<StreamDriver> accept)
    {
        var certificate = CreateCertificate();
        var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        new Thread(() =>
        {
            while (true)
            {
                var client = listener.AcceptTcpClient();
                client.NoDelay = true;
                var stream = new SslStream(client.GetStream());
                stream.AuthenticateAsServer(certificate);
                var driver = new StreamDriver(hub, stream, "tcp");
                hub.Post(() =>
                {
                    accept(driver);
                    driver.Start();
                });
            }
        })
        {
            IsBackground = true,
        }.Start();
        return ((IPEndPoint)listener.LocalEndpoint).Port;
    }

    public static System.IO.Stream Connect(NetworkStream socket)
    {
        if (!IsEnabled)
        {
            return socket;
        }
        // The certificate is self-signed.
        var stream = new SslStream(socket, false, (_, certificate, _, _) => certificate != null);
        stream.AuthenticateAsClient(Host);
        if (Environment.GetEnvironmentVariable("PRINT_CIPHER") != null)
        {
            Console.Error.WriteLine($"{stream.SslProtocol} {stream.NegotiatedCipherSuite}");
        }
        return stream;
    }

    private static X509Certificate2 CreateCertificate()
    {
        using var key = ECDsa.Create(ECCurve.NamedCurves.nistP256);
        var request = new CertificateRequest($"CN={Host}", key, HashAlgorithmName.SHA256);
        var now = DateTimeOffset.UtcNow;
        using var certificate = request.CreateSelfSigned(now.AddDays(-1), now.AddDays(1));
        return X509CertificateLoader.LoadPkcs12(certificate.Export(X509ContentType.Pfx), null);
    }
}
