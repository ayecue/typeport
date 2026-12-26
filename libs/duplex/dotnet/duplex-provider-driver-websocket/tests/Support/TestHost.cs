using System.Collections.Concurrent;
using System.Net;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Hosting.Server;
using Microsoft.AspNetCore.Hosting.Server.Features;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;
using Typeport.Duplex.IO.WebSocket;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Provider.Driver.WebSocket.Tests.Support;

/// <summary>Serves the listener with Kestrel, and runs its hub on a dedicated thread.</summary>
internal sealed class TestHost : IAsyncDisposable
{
    public const string Path = "/duplex";
    public const string Origin = "https://example.com";
    public const string Authority = "example.com:8080";

    public static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(10);

    private readonly WebApplication application;

    private TestHost(WebApplication application, Hub hub, WebSocketListener listener)
    {
        this.application = application;
        Hub = hub;
        Listener = listener;
        var address = application
            .Services.GetRequiredService<IServer>()
            .Features.Get<IServerAddressesFeature>()!
            .Addresses.Single();
        Address = new Uri(address);
        Destination = new Uri(address.Replace("http:", "ws:") + Path);
    }

    public Hub Hub { get; }

    public WebSocketListener Listener { get; }

    public Uri Address { get; }

    public Uri Destination { get; }

    /// <summary>The reason each provider channel closed with.</summary>
    public BlockingCollection<ErrorCode> CloseReasons { get; } = [];

    public static async Task<TestHost> StartAsync(
        Action<Transport, TestHost?>? configure = null,
        WebSocketLimits? limits = null,
        int maxConnections = 8
    )
    {
        var hub = new Hub();
        hub.Start();
        TestHost? host = null;
        var listener = new WebSocketListener(
            hub,
            new WebSocketListenerOptions(
                new UpgradePolicy(Path, OriginPolicy.CreateExact(Origin)),
                limits ?? new WebSocketLimits(),
                maxConnections
            ),
            transport => (configure ?? AttachAdder)(transport, host)
        );
        var builder = WebApplication.CreateSlimBuilder();
        builder.Logging.ClearProviders();
        builder.WebHost.ConfigureKestrel(options => options.Listen(IPAddress.Loopback, 0));
        var application = builder.Build();
        application.UseWebSockets();
        application.Map("/{**path}", listener.HandleAsync);
        await application.StartAsync(TestContext.Current.CancellationToken);
        return host = new TestHost(application, hub, listener);
    }

    public static void AttachAdder(Transport transport, TestHost? host)
    {
        var channel = new CalculatorChannel(transport, new Adder());
        channel.OnClose += reason => host?.CloseReasons.Add(reason);
    }

    public Task RunAsync(Action action) => RunAsync(Hub, action);

    public static async Task RunAsync(Hub hub, Action action)
    {
        var completion = new TaskCompletionSource(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        Assert.True(
            hub.Post(() =>
            {
                try
                {
                    action();
                    completion.SetResult();
                }
                catch (Exception error)
                {
                    completion.SetException(error);
                }
            })
        );
        await completion.Task.WaitAsync(WaitLimit);
    }

    public ErrorCode TakeCloseReason() =>
        CloseReasons.TryTake(out var reason, WaitLimit)
            ? reason
            : throw new TimeoutException("no channel closed");

    /// <summary>Stops the hub, which reports the first failure of its callbacks.</summary>
    public Task<T> StopWithFailureAsync<T>()
        where T : Exception =>
        Assert.ThrowsAsync<T>(() =>
            Hub.StopAsync(() => { }).WaitAsync(WaitLimit, TestContext.Current.CancellationToken)
        );

    public async ValueTask DisposeAsync()
    {
        Listener.Dispose();
        Hub.Stop();
        await application.StopAsync().WaitAsync(WaitLimit);
        await application.DisposeAsync();
    }
}
