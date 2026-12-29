using System.Net;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.Extensions.Logging;
using Typeport.Duplex.Client.Driver.Http;
using Typeport.Duplex.Client.Driver.Stream;
using Typeport.Duplex.Client.Driver.WebSocket;
using Typeport.Duplex.Client.Driver.Worker;
using Typeport.Duplex.IO.Http;
using Typeport.Duplex.IO.WebSocket;
using Typeport.Duplex.Provider.Driver.Http;
using Typeport.Duplex.Provider.Driver.Stream;
using Typeport.Duplex.Provider.Driver.WebSocket;
using Typeport.Duplex.Provider.Driver.Worker;
using CalcClient = Typeport.Duplex.TestSupport.Calculator.Client;
using CalcProvider = Typeport.Duplex.TestSupport.Calculator.Provider;
using CalcV2Provider = Typeport.Duplex.TestSupport.Calculator.V2.Provider;
using LoginProvider = Typeport.Duplex.TestSupport.Login.Provider;
using TrackingProvider = Typeport.Duplex.TestSupport.Tracking.Provider;
using VaultProvider = Typeport.Duplex.TestSupport.Vault.Provider;

namespace Typeport.Duplex.TestSupport.Drivers;

public sealed record ProviderBundle(
    CalcProvider.CalculatorChannel Calculator,
    LoginProvider.ServiceChannel Login,
    TrackingProvider.TrackerChannel Tracking,
    VaultProvider.KeeperChannel? Vault
);

public static class TestDrivers
{
    public static CalcProvider.CalculatorChannel AttachCalculatorProvider(
        Transport transport,
        ChannelOptions? options = null
    )
    {
        var router = new DivisionRouter();
        var channel = new CalcProvider.CalculatorChannel(
            transport,
            router,
            options ?? new ChannelOptions { StreamWindow = 8 }
        );
        router.Channel = channel;
        return channel;
    }

    public static ProviderBundle AttachAllProviders(
        Transport transport,
        bool secure = false,
        ChannelOptions? options = null
    )
    {
        var opts = options ?? new ChannelOptions { StreamWindow = 8 };
        var calculator = AttachCalculatorProvider(transport, opts);
        var login = new LoginProvider.ServiceChannel(transport, new LoginDirectoryRouter(), opts);
        var tracking = new TrackingProvider.TrackerChannel(
            transport,
            new EchoTrackerRouter(),
            opts
        );
        VaultProvider.KeeperChannel? vault = secure
            ? new VaultProvider.KeeperChannel(transport, new VaultKeeperRouter(), opts)
            : null;
        return new ProviderBundle(calculator, login, tracking, vault);
    }

    public static CalcClient.UserChannel AttachCalculatorClient(
        Transport transport,
        ConfirmationPolicy policy,
        ChannelOptions? options = null
    ) => new(transport, policy, options ?? new ChannelOptions { StreamWindow = 8 });

    private static ITransportSecurity? CreateClientSecurity(
        bool secure,
        bool signedBatches,
        bool untrusted
    ) =>
        !secure ? null
        : untrusted ? TestSecurity.CreateUntrustedClientNoise(signedBatches)
        : TestSecurity.CreateClientNoise(signedBatches);

    public static TcpServer StartTcpProvider(
        Hub hub,
        bool secure = false,
        bool signedBatches = true,
        Action<CalcProvider.CalculatorChannel>? onChannel = null
    )
    {
        ITransportSecurity? security = secure
            ? TestSecurity.CreateProviderNoise(signedBatches)
            : null;
        var server = new TcpServer(
            hub,
            new IPEndPoint(IPAddress.Loopback, 0),
            transport =>
            {
                var bundle = AttachAllProviders(transport, secure);
                transport.OnShutdown += transport.Disconnect;
                onChannel?.Invoke(bundle.Calculator);
            },
            security
        );
        server.Start();
        return server;
    }

    public static TcpServer StartTcpV2Provider(Hub hub, bool strict = false)
    {
        var server = new TcpServer(
            hub,
            new IPEndPoint(IPAddress.Loopback, 0),
            transport =>
            {
                var router = new DivisionV2Router();
                var options = new ProviderOptions(
                    new ChannelOptions { StreamWindow = 8 },
                    strict ? null : [new CalculatorMigration1Impl()]
                );
                var channel = new CalcV2Provider.CalculatorChannel(transport, router, options);
                router.Channel = channel;
                transport.OnShutdown += transport.Disconnect;
            }
        );
        server.Start();
        return server;
    }

    public static async Task<PreparedTransport> ConnectTcpClientAsync(
        Hub hub,
        int port,
        bool secure = false,
        bool signedBatches = true,
        CancellationToken cancellation = default,
        bool untrusted = false
    )
    {
        var driver = await ClientStreamDriver.ConnectAsync("127.0.0.1", port, cancellation);
        var security = CreateClientSecurity(secure, signedBatches, untrusted);
        var tcs = new TaskCompletionSource<PreparedTransport>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        if (
            !hub.Post(() =>
            {
                try
                {
                    tcs.SetResult(driver.Prepare(hub, security: security));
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
            throw new InvalidOperationException("Hub stopped before TCP client prepared.");
        }
        return await tcs.Task;
    }

    public static async Task<(
        WebApplication App,
        HttpProvider Provider,
        Uri Url
    )> StartHttpProviderAsync(
        Hub hub,
        HttpMode mode,
        bool secure = false,
        bool signedBatches = true,
        string? allowOrigin = null,
        CancellationToken cancellation = default
    )
    {
        ITransportSecurity? security = secure
            ? TestSecurity.CreateProviderNoise(signedBatches)
            : null;
        var options = new ProviderHttpOptions(mode, 16, 32, allowOrigin: allowOrigin);
        var provider = new HttpProvider(
            hub,
            options,
            transport =>
            {
                _ = AttachAllProviders(transport, secure);
            },
            security: security
        );
        var builder = WebApplication.CreateSlimBuilder();
        builder.WebHost.UseUrls("http://127.0.0.1:0");
        builder.Logging.ClearProviders();
        var app = builder.Build();
        app.Run(provider.HandleAsync);
        await app.StartAsync(cancellation);
        var url = new Uri(app.Urls.Single() + "/duplex");
        return (app, provider, url);
    }

    public static PreparedTransport PrepareHttpClient(
        Hub hub,
        Uri url,
        HttpMode mode,
        bool secure = false,
        bool signedBatches = true,
        bool untrusted = false
    )
    {
        var driver = new HttpDriver(new ClientHttpOptions(url, mode));
        var security = CreateClientSecurity(secure, signedBatches, untrusted);
        return Transport.Prepare(hub, driver, security: security);
    }

    public static async Task<(
        WebApplication App,
        WebSocketListener Listener,
        Uri Url
    )> StartWebSocketProviderAsync(
        Hub hub,
        bool secure = false,
        bool signedBatches = true,
        OriginPolicy? origin = null,
        CancellationToken cancellation = default
    )
    {
        ITransportSecurity? security = secure
            ? TestSecurity.CreateProviderNoise(signedBatches)
            : null;
        var listener = new WebSocketListener(
            hub,
            new WebSocketListenerOptions(
                new UpgradePolicy("/duplex", origin ?? OriginPolicy.Any),
                new WebSocketLimits(),
                16,
                security: security
            ),
            transport =>
            {
                _ = AttachAllProviders(transport, secure);
            }
        );
        var builder = WebApplication.CreateSlimBuilder();
        builder.WebHost.UseUrls("http://127.0.0.1:0");
        builder.Logging.ClearProviders();
        var app = builder.Build();
        app.UseWebSockets();
        app.Run(listener.HandleAsync);
        await app.StartAsync(cancellation);
        var httpUrl = new Uri(app.Urls.Single());
        var wsUrl = new Uri($"ws://127.0.0.1:{httpUrl.Port}/duplex");
        return (app, listener, wsUrl);
    }

    public static async Task<(
        WebSocketConnection Connection,
        PreparedTransport Owner
    )> ConnectWebSocketClientAsync(
        Hub hub,
        Uri url,
        bool secure = false,
        bool signedBatches = true,
        CancellationToken cancellation = default,
        bool untrusted = false
    )
    {
        var connection = await WebSocketConnector.ConnectAsync(url, cancellation: cancellation);
        var security = CreateClientSecurity(secure, signedBatches, untrusted);
        var tcs = new TaskCompletionSource<PreparedTransport>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        if (
            !hub.Post(() =>
            {
                try
                {
                    tcs.SetResult(WebSocketConnector.Prepare(hub, connection, security: security));
                }
                catch (Exception error)
                {
                    connection.Dispose();
                    tcs.SetException(error);
                }
            })
        )
        {
            connection.Dispose();
            throw new InvalidOperationException("Hub stopped before WebSocket client prepared.");
        }
        return (connection, await tcs.Task);
    }

    public static PreparedTransport PrepareStdioProvider(
        Hub hub,
        bool secure = false,
        bool signedBatches = true
    ) =>
        ProviderWorkerDriver.PrepareStdio(
            hub,
            security: secure ? TestSecurity.CreateProviderNoise(signedBatches) : null
        );

    public static PreparedTransport PrepareProcessClient(
        Hub hub,
        string fileName,
        IReadOnlyList<string> arguments,
        bool secure = false,
        bool signedBatches = true,
        bool untrusted = false
    )
    {
        var info = new System.Diagnostics.ProcessStartInfo(fileName)
        {
            UseShellExecute = false,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
        };
        foreach (var arg in arguments)
            info.ArgumentList.Add(arg);
        return ClientWorkerDriver.PrepareProcess(
            hub,
            info,
            security: CreateClientSecurity(secure, signedBatches, untrusted)
        );
    }
}
