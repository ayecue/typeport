using System.Diagnostics;
using System.Net;
using System.Net.Security;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using Typeport.Duplex.Client.Driver.Stream;
using Typeport.Duplex.IO.Stream;
using Typeport.Duplex.Provider.Driver.Stream;
using ServiceSide = Typeport.Duplex.TestSupport.Calculator.Provider;
using UserSide = Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Bench.Clients;

internal sealed class ClientServer(string mode = "notifications") : IDisposable
{
    private readonly Hub hub = new();
    private TcpServer? provider;
    private TcpListener? listener;
    private X509Certificate2? certificate;
    private volatile bool isStopped;

    public const string LargeReplyRequest = "reply with a large note";

    private static readonly Dictionary<string, uint> NoCounts = new();
    private static readonly ServiceSide.Progress SmallProgress = new(
        ServiceSide.Phase.Active,
        null,
        [],
        NoCounts
    );
    private static readonly ServiceSide.Progress LargeProgress = new(
        ServiceSide.Phase.Active,
        null,
        [],
        NoCounts,
        new string('a', 60_000)
    );
    private static readonly UserSide.Log LargeLog = new(new string('x', 3 << 20));

    private bool ServesCalculator => mode is "notifications" or "streams" or "send-all";

    public int Start()
    {
        if (mode is not ("notifications" or "streams" or "send-all" or "owned"))
            throw new ArgumentException($"Unsupported server mode: {mode}", nameof(mode));

        hub.Start();
        if (ClientTls.IsEnabled)
            return StartTls();

        if (ServesCalculator)
        {
            var endpoint = new IPEndPoint(IPAddress.Loopback, 0);
            provider = new TcpServer(hub, endpoint, OpenChannel, ClientNoise.CreateServer());
            provider.Start();
            return provider.Endpoint.Port;
        }

        return StartClientTcp();
    }

    public void Dispose()
    {
        isStopped = true;
        try
        {
            provider?.Dispose();
            listener?.Stop();
        }
        finally
        {
            try
            {
                // StopAsync also reports failures from callbacks on the hub thread.
                hub.StopAsync(() => { })
                    .WaitAsync(TimeSpan.FromSeconds(10))
                    .GetAwaiter()
                    .GetResult();
            }
            finally
            {
                certificate?.Dispose();
            }
        }
    }

    public static void Run(string mode = "notifications")
    {
        using var server = new ClientServer(mode);
        Console.WriteLine(server.Start());
        using var process = Process.GetCurrentProcess();
        while (Console.ReadLine() != null)
        {
            process.Refresh();
            Console.WriteLine(
                FormattableString.Invariant(
                    $"{process.TotalProcessorTime.TotalMilliseconds} {process.WorkingSet64} {GC.GetTotalAllocatedBytes()}"
                )
            );
        }
    }

    private int StartClientTcp()
    {
        listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var port = ((IPEndPoint)listener.LocalEndpoint).Port;
        var security = ClientNoise.CreateServer();
        new Thread(() => AcceptPlainClients(listener, security))
        {
            IsBackground = true,
            Name = "duplex bench acceptor",
        }.Start();
        return port;
    }

    private void AcceptPlainClients(TcpListener tcpListener, ITransportSecurity? security)
    {
        while (!isStopped)
        {
            TcpClient client;
            try
            {
                client = tcpListener.AcceptTcpClient();
            }
            catch (Exception error)
                when (error
                        is SocketException
                            or ObjectDisposedException
                            or InvalidOperationException
                )
            {
                return;
            }
            if (
                !hub.Post(() =>
                {
                    if (isStopped || hub.StopToken.IsCancellationRequested)
                    {
                        client.Dispose();
                        return;
                    }
                    StreamDriver driver;
                    try
                    {
                        driver = ClientStreamDriver.CreateFromTcpClient(client);
                    }
                    catch (Exception error)
                        when (error is SocketException or InvalidOperationException)
                    {
                        return;
                    }
                    PrepareAndStart(driver, security);
                })
            )
            {
                client.Dispose();
                return;
            }
        }
    }

    private int StartTls()
    {
        var credentials = Environment.GetEnvironmentVariable("TLS_CREDENTIALS");
        certificate = string.IsNullOrEmpty(credentials)
            ? CreateSelfSignedCertificate()
            : LoadPemCertificate(credentials);
        listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var port = ((IPEndPoint)listener.LocalEndpoint).Port;
        var roles = ServesCalculator ? DriverRoles.Provider : DriverRoles.Client;
        new Thread(() => AcceptTlsClients(listener, certificate, roles))
        {
            IsBackground = true,
            Name = "duplex bench tls acceptor",
        }.Start();
        return port;
    }

    private void AcceptTlsClients(TcpListener tcpListener, X509Certificate2 cert, DriverRoles roles)
    {
        while (!isStopped)
        {
            Socket socket;
            try
            {
                socket = tcpListener.AcceptSocket();
            }
            catch (Exception error)
                when (error
                        is SocketException
                            or ObjectDisposedException
                            or InvalidOperationException
                )
            {
                return;
            }
            ThreadPool.UnsafeQueueUserWorkItem(
                _ => AuthenticateTlsClient(socket, cert, roles),
                null
            );
        }
    }

    private void AuthenticateTlsClient(Socket socket, X509Certificate2 cert, DriverRoles roles)
    {
        SslStream? stream = null;
        try
        {
            socket.NoDelay = true;
            stream = new SslStream(new NetworkStream(socket, true));
            stream.AuthenticateAsServer(cert);
        }
        catch (Exception)
        {
            stream?.Dispose();
            socket.Dispose();
            return;
        }
        var authenticated = stream;
        if (
            !hub.Post(() =>
            {
                if (isStopped || hub.StopToken.IsCancellationRequested)
                {
                    authenticated.Dispose();
                    return;
                }
                var driver = StreamDriver.CreateFromStream(authenticated, roles, "tcp");
                PrepareAndStart(driver, null);
            })
        )
        {
            authenticated.Dispose();
        }
    }

    private void PrepareAndStart(StreamDriver driver, ITransportSecurity? security)
    {
        PreparedTransport owner;
        try
        {
            owner = driver.Prepare(hub, null, security);
        }
        catch (InvalidOperationException error) when (IsRefusal(error))
        {
            return;
        }
        if (isStopped || hub.StopToken.IsCancellationRequested)
        {
            owner.Dispose();
            return;
        }
        try
        {
            OpenChannel(owner.Transport, driver);
            if (owner.Transport.EndReason == null)
                owner.Start();
        }
        catch (InvalidOperationException error) when (IsRefusal(error))
        {
            owner.Dispose();
        }
        catch
        {
            owner.Dispose();
            throw;
        }
    }

    private bool IsRefusal(InvalidOperationException error) =>
        error.InnerException is OperationCanceledException refusal
        && refusal.CancellationToken == hub.StopToken;

    private static X509Certificate2 LoadPemCertificate(string tlsDir)
    {
        using var pem = X509Certificate2.CreateFromPemFile(
            Path.Combine(tlsDir, "cert.pem"),
            Path.Combine(tlsDir, "key.pem")
        );
        return X509CertificateLoader.LoadPkcs12(pem.Export(X509ContentType.Pfx), null);
    }

    private static X509Certificate2 CreateSelfSignedCertificate()
    {
        using var key = ECDsa.Create(ECCurve.NamedCurves.nistP256);
        var request = new CertificateRequest("CN=localhost", key, HashAlgorithmName.SHA256);
        var now = DateTimeOffset.UtcNow;
        using var cert = request.CreateSelfSigned(now.AddDays(-1), now.AddDays(1));
        return X509CertificateLoader.LoadPkcs12(cert.Export(X509ContentType.Pfx), null);
    }

    private void OpenChannel(Transport transport, StreamDriver driver)
    {
        var options = new ChannelOptions { WithoutHealthCheck = true };
        switch (mode)
        {
            case "notifications":
            {
                var responder = new NotificationResponder();
                responder.Channel = new ServiceSide.CalculatorChannel(
                    transport,
                    responder,
                    options
                );
                break;
            }
            case "streams":
            {
                _ = new ServiceSide.CalculatorChannel(transport, new StreamResponder(), options);
                break;
            }
            case "send-all":
            {
                _ = new ServiceSide.CalculatorChannel(transport, new SendAllResponder(), options);
                break;
            }
            case "owned":
            {
                var responder = new QuestionResponder(driver);
                responder.Channel = new UserSide.UserChannel(transport, responder, options);
                break;
            }
        }
    }

    private sealed class NotificationResponder : ServiceSide.CalculatorRouter
    {
        public ServiceSide.CalculatorChannel? Channel { get; set; }

        public override void HandleLog(ServiceSide.Log message) =>
            Channel!.Send(message.Text == LargeReplyRequest ? LargeProgress : SmallProgress);
    }

    private sealed class StreamResponder : ServiceSide.CalculatorRouter
    {
        public override async ValueTask<ulong> HandleCount(
            ServiceSide.Count message,
            IRequestContext<ulong> context,
            IResponseWriter<ServiceSide.Phase, uint> writer
        )
        {
            await writer.StartAsync(ServiceSide.Phase.Active);
            var sum = 0UL;
            for (var value = 1u; value <= message.To; value++)
            {
                await writer.WriteAsync(value);
                sum += value;
            }
            return sum;
        }
    }

    private sealed class SendAllResponder : ServiceSide.CalculatorRouter
    {
        public override async ValueTask<ulong> HandleCount(
            ServiceSide.Count message,
            IRequestContext<ulong> context,
            IResponseWriter<ServiceSide.Phase, uint> writer
        )
        {
            await writer.StartAsync(ServiceSide.Phase.Active);
            await writer.WriteAllAsync(CountItems(message.To));
            return (ulong)message.To * (message.To + 1) / 2;
        }

        private static IEnumerable<uint> CountItems(uint to)
        {
            for (var value = 1u; value <= to; value++)
                yield return value;
        }
    }

    private sealed class QuestionResponder(StreamDriver driver) : UserSide.UserRouter
    {
        public UserSide.UserChannel? Channel { get; set; }

        public override ValueTask<bool> HandleConfirm(
            UserSide.Confirm message,
            IRequestContext<bool> context
        )
        {
            if (message.Question == "pause?")
            {
                var user = Channel!;
                for (var index = 0; index < 3; index++)
                    user.Send(LargeLog);
                StartQueueSampler(user, driver);
            }
            return new ValueTask<bool>(message.Question.EndsWith('?'));
        }

        private static void StartQueueSampler(UserSide.UserChannel user, StreamDriver driver)
        {
            Timer? timer = null;
            timer = new Timer(
                _ =>
                {
                    var queued = driver.QueuedBytes;
                    Console.WriteLine($"queued {queued}");
                    if (queued == 0 || user.CloseReason != null)
                        timer?.Dispose();
                },
                null,
                TimeSpan.FromMilliseconds(250),
                TimeSpan.FromMilliseconds(250)
            );
        }
    }
}
