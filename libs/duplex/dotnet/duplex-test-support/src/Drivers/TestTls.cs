using System.Net;
using System.Net.Security;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using Typeport.Duplex.Client.Driver.Stream;
using Typeport.Duplex.Provider.Driver.Stream;

namespace Typeport.Duplex.TestSupport.Drivers;

public static class TestTls
{
    private const string Host = "localhost";

    public static bool IsEnabled => Environment.GetEnvironmentVariable("ENCRYPTION") == "tls";

    /// <summary>Returns the port. Stopping the hub closes the listener and the clients without a driver.</summary>
    public static int Listen(Hub hub, Action<Transport> accept) =>
        new Server(hub, accept, CreateCertificate()).Start();

    /// <summary>Listens with a PEM cert.pem + key.pem pair loaded from <paramref name="tlsDir"/>.</summary>
    public static int ListenFromPem(Hub hub, string tlsDir, Action<Transport> accept) =>
        new Server(hub, accept, LoadPemCertificate(tlsDir)).Start();

    public static async Task<PreparedTransport> ConnectFromPemAsync(
        Hub hub,
        int port,
        string tlsDir,
        CancellationToken cancellation = default
    )
    {
        using var expected = X509CertificateLoader.LoadCertificateFromFile(
            Path.Combine(tlsDir, "cert.pem")
        );
        var expectedThumbprint = expected.Thumbprint;
        var client = new TcpClient { NoDelay = true };
        await client.ConnectAsync(IPAddress.Loopback, port, cancellation);
        var ssl = new SslStream(
            client.GetStream(),
            false,
            (_, cert, _, _) =>
                cert is not null
                && string.Equals(
                    new X509Certificate2(cert).Thumbprint,
                    expectedThumbprint,
                    StringComparison.OrdinalIgnoreCase
                )
        );
        try
        {
            await ssl.AuthenticateAsClientAsync(
                new SslClientAuthenticationOptions { TargetHost = Host },
                cancellation
            );
        }
        catch
        {
            ssl.Dispose();
            client.Dispose();
            throw;
        }

        var driver = ClientStreamDriver.CreateFromStream(ssl, "tcp");
        var tcs = new TaskCompletionSource<PreparedTransport>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        if (
            !hub.Post(() =>
            {
                try
                {
                    tcs.SetResult(driver.Prepare(hub));
                }
                catch (Exception error)
                {
                    driver.Dispose();
                    tcs.SetException(error);
                }
            })
        )
        {
            driver.Dispose();
            throw new InvalidOperationException("Hub stopped before TLS client prepared.");
        }
        return await tcs.Task;
    }

    private static X509Certificate2 LoadPemCertificate(string tlsDir)
    {
        using var pem = X509Certificate2.CreateFromPemFile(
            Path.Combine(tlsDir, "cert.pem"),
            Path.Combine(tlsDir, "key.pem")
        );
        return X509CertificateLoader.LoadPkcs12(pem.Export(X509ContentType.Pfx), null);
    }

    public static System.IO.Stream Connect(NetworkStream socket)
    {
        if (!IsEnabled)
        {
            return socket;
        }
        // The certificate is self-signed.
        var stream = new SslStream(socket, false, (_, certificate, _, _) => certificate != null);
        try
        {
            stream.AuthenticateAsClient(Host);
        }
        catch
        {
            stream.Dispose();
            throw;
        }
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

    /// <summary>Authenticates one client at a time on its own thread and opens their drivers on the hub.</summary>
    private sealed class Server(Hub hub, Action<Transport> accept, X509Certificate2 certificate)
    {
        private readonly TcpListener listener = new(IPAddress.Loopback, 0);
        private readonly object syncRoot = new();
        private readonly Queue<SslStream> pendingStreams = new();
        private Socket? unauthenticatedSocket;
        private bool isStopped;

        public int Start()
        {
            listener.Start();
            var port = ((IPEndPoint)listener.LocalEndpoint).Port;
            hub.StopToken.Register(Stop);
            new Thread(AcceptClients) { IsBackground = true }.Start();
            return port;
        }

        private void AcceptClients()
        {
            while (true)
            {
                Socket socket;
                try
                {
                    socket = listener.AcceptSocket();
                }
                catch (Exception error)
                    when (error
                            is SocketException
                                or ObjectDisposedException
                                or InvalidOperationException
                    )
                {
                    // The listener has stopped.
                    return;
                }
                if (!TryBeginAuthentication(socket))
                    return;
                var stream = Authenticate(socket);
                if (!TryEndAuthentication(stream))
                    return;
                if (stream != null && !hub.Post(OpenNext))
                {
                    Stop();
                    return;
                }
            }
        }

        private bool TryBeginAuthentication(Socket socket)
        {
            lock (syncRoot)
            {
                if (!isStopped)
                {
                    unauthenticatedSocket = socket;
                    return true;
                }
            }
            socket.Dispose();
            return false;
        }

        /// <summary>Closes a client that fails the handshake and returns null.</summary>
        private SslStream? Authenticate(Socket socket)
        {
            SslStream? stream = null;
            try
            {
                socket.NoDelay = true;
                stream = new SslStream(new NetworkStream(socket, true));
                stream.AuthenticateAsServer(certificate);
                return stream;
            }
            catch (Exception)
            {
                // Closing the socket during the handshake can cause any exception. None may escape this thread.
                stream?.Dispose();
                socket.Dispose();
                return null;
            }
        }

        private bool TryEndAuthentication(SslStream? stream)
        {
            lock (syncRoot)
            {
                unauthenticatedSocket = null;
                if (!isStopped)
                {
                    if (stream != null)
                        pendingStreams.Enqueue(stream);
                    return true;
                }
            }
            stream?.Dispose();
            return false;
        }

        private void OpenNext()
        {
            SslStream stream;
            lock (syncRoot)
            {
                if (isStopped)
                    return;
                stream = pendingStreams.Dequeue();
            }
            PreparedTransport? owner = null;
            try
            {
                owner = ProviderStreamDriver.CreateFromStream(stream, "tcp").Prepare(hub);
                if (hub.StopToken.IsCancellationRequested)
                {
                    owner.Dispose();
                    return;
                }
                accept(owner.Transport);
                owner.Start();
            }
            catch (InvalidOperationException error) when (IsRefusal(error))
            {
                owner?.Dispose();
            }
            catch
            {
                owner?.Dispose();
                throw;
            }
        }

        /// <summary>A stop can begin at any time, even while the callback attaches a channel.</summary>
        private bool IsRefusal(InvalidOperationException error) =>
            error.InnerException is OperationCanceledException refusal
            && refusal.CancellationToken == hub.StopToken;

        /// <summary>Closing the socket interrupts a handshake that waits for its client.</summary>
        private void Stop()
        {
            lock (syncRoot)
            {
                isStopped = true;
                unauthenticatedSocket?.Dispose();
                while (pendingStreams.Count > 0)
                    pendingStreams.Dequeue().Dispose();
            }
            listener.Stop();
        }
    }
}
