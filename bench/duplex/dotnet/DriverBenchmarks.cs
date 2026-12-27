using System.Net;
using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.Extensions.Logging;
using Typeport.Duplex.Client.Driver.Http;
using Typeport.Duplex.Client.Driver.Stream;
using Typeport.Duplex.Client.Driver.WebSocket;
using Typeport.Duplex.Client.Driver.Worker;
using Typeport.Duplex.IO.Http;
using Typeport.Duplex.IO.Stream;
using Typeport.Duplex.IO.WebSocket;
using Typeport.Duplex.Provider.Driver.Http;
using Typeport.Duplex.Provider.Driver.Stream;
using Typeport.Duplex.Provider.Driver.WebSocket;
using Typeport.Duplex.Provider.Driver.Worker;
using Typeport.Duplex.TestSupport;
using ServiceSide = Typeport.Duplex.TestSupport.Calculator.Provider;
using UserSide = Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Bench;

/// <summary>Concurrent request latency across every .NET Duplex transport driver.</summary>
[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class DriverBenchmarks
{
    private static readonly UserSide.Add Addition = new(1, 2);

    private Hub hub = null!;
    private Hub workerHostHub = null!;
    private PreparedTransport? workerHostOwner;
    private readonly List<IDisposable> disposables = [];
    private WebApplication? webApp;
    private UserSide.UserChannel memoryUser = null!;
    private UserSide.UserChannel workerUser = null!;
    private UserSide.UserChannel tcpUser = null!;
    private UserSide.UserChannel webSocketUser = null!;
    private UserSide.UserChannel httpStreamUser = null!;
    private UserSide.UserChannel httpEventsUser = null!;
    private UserSide.UserChannel httpLongPollUser = null!;

    [Params(1, 128)]
    public int Count { get; set; }

    [GlobalSetup]
    public async Task SetUp()
    {
        hub = new Hub();
        hub.Start();
        workerHostHub = new Hub();
        workerHostHub.Start();

        // 1. In-memory hub link
        memoryUser = await PostAsync(() =>
        {
            var clientDriver = new AsyncLinkDriver(hub);
            var providerDriver = new AsyncLinkDriver(hub);
            clientDriver.Peer = providerDriver;
            providerDriver.Peer = clientDriver;
            var clientOwner = Transport.Prepare(hub, clientDriver);
            var providerOwner = Transport.Prepare(hub, providerDriver);
            disposables.Add(clientOwner);
            disposables.Add(providerOwner);
            _ = new ServiceSide.CalculatorChannel(
                providerOwner.Transport,
                new Adder(),
                new ChannelOptions { WithoutHealthCheck = true }
            );
            var user = new UserSide.UserChannel(
                clientOwner.Transport,
                new UserSide.UserRouter(),
                new ChannelOptions { WithoutHealthCheck = true }
            );
            providerOwner.Start();
            clientOwner.Start();
            return user;
        });

        // 2. Worker port (in-process port pair across separate hubs)
        var clientPort = await PostAsync(
            workerHostHub,
            () =>
            {
                workerHostOwner = ProviderWorkerDriver.PrepareHost(workerHostHub, out var port);
                _ = new ServiceSide.CalculatorChannel(
                    workerHostOwner.Transport,
                    new Adder(),
                    new ChannelOptions { WithoutHealthCheck = true }
                );
                workerHostOwner.Start();
                return port;
            }
        );
        workerUser = await PostAsync(() =>
        {
            var clientOwner = ClientWorkerDriver.Prepare(hub, clientPort);
            disposables.Add(clientOwner);
            var user = new UserSide.UserChannel(
                clientOwner.Transport,
                new UserSide.UserRouter(),
                new ChannelOptions { WithoutHealthCheck = true }
            );
            clientOwner.Start();
            return user;
        });

        // 3. TCP stream driver
        var tcpServer = new TcpServer(
            hub,
            new IPEndPoint(IPAddress.Loopback, 0),
            transport =>
                _ = new ServiceSide.CalculatorChannel(
                    transport,
                    new Adder(),
                    new ChannelOptions { WithoutHealthCheck = true }
                )
        );
        tcpServer.Start();
        disposables.Add(tcpServer);
        var tcpDriver = await ClientStreamDriver.ConnectAsync(tcpServer.Endpoint);
        disposables.Add(tcpDriver);
        tcpUser = await PostAsync(() =>
        {
            var owner = Transport.Prepare(hub, tcpDriver);
            disposables.Add(owner);
            var user = new UserSide.UserChannel(
                owner.Transport,
                new UserSide.UserRouter(),
                new ChannelOptions { WithoutHealthCheck = true }
            );
            owner.Start();
            return user;
        });

        // 4. WebSocket & HTTP (Stream / SSE / LongPoll) over Kestrel loopback
        var httpStreamProvider = CreateHttpProvider(HttpMode.Stream, "/stream");
        var httpEventsProvider = CreateHttpProvider(HttpMode.Events, "/events");
        var httpLongPollProvider = CreateHttpProvider(HttpMode.LongPoll, "/poll");
        disposables.Add(httpStreamProvider);
        disposables.Add(httpEventsProvider);
        disposables.Add(httpLongPollProvider);

        var builder = WebApplication.CreateSlimBuilder();
        builder.WebHost.UseUrls("http://127.0.0.1:0");
        builder.Logging.ClearProviders();
        webApp = builder.Build();
        webApp.UseWebSockets();
        webApp.Map(
            "/ws",
            async context =>
            {
                var socket = await context.WebSockets.AcceptWebSocketAsync();
                var accepted = new WebSocketConnection(socket);
                hub.Post(() =>
                {
                    var owner = WebSocketProvider.Prepare(hub, accepted);
                    disposables.Add(owner);
                    _ = new ServiceSide.CalculatorChannel(
                        owner.Transport,
                        new Adder(),
                        new ChannelOptions { WithoutHealthCheck = true }
                    );
                    owner.Start();
                });
                await accepted.Completion;
            }
        );
        ((IApplicationBuilder)webApp).Map(
            "/stream",
            branch => branch.Run(httpStreamProvider.HandleAsync)
        );
        ((IApplicationBuilder)webApp).Map(
            "/events",
            branch => branch.Run(httpEventsProvider.HandleAsync)
        );
        ((IApplicationBuilder)webApp).Map(
            "/poll",
            branch => branch.Run(httpLongPollProvider.HandleAsync)
        );
        await webApp.StartAsync();

        var baseAddress = webApp.Urls.Single();
        var wsConnection = await WebSocketConnector.ConnectAsync(
            new Uri(baseAddress.Replace("http://", "ws://") + "/ws")
        );
        disposables.Add(wsConnection);
        webSocketUser = await PostAsync(() =>
        {
            var owner = WebSocketConnector.Prepare(hub, wsConnection);
            disposables.Add(owner);
            var user = new UserSide.UserChannel(
                owner.Transport,
                new UserSide.UserRouter(),
                new ChannelOptions { WithoutHealthCheck = true }
            );
            owner.Start();
            return user;
        });

        httpStreamUser = await ConnectHttpAsync(new Uri(baseAddress + "/stream"), HttpMode.Stream);
        httpEventsUser = await ConnectHttpAsync(new Uri(baseAddress + "/events"), HttpMode.Events);
        httpLongPollUser = await ConnectHttpAsync(
            new Uri(baseAddress + "/poll"),
            HttpMode.LongPoll
        );

        // Warm up connections so handshakes are complete before measuring.
        await SendBatchAsync(memoryUser, 1);
        await SendBatchAsync(workerUser, 1);
        await SendBatchAsync(tcpUser, 1);
        await SendBatchAsync(webSocketUser, 1);
        await SendBatchAsync(httpStreamUser, 1);
        await SendBatchAsync(httpEventsUser, 1);
        await SendBatchAsync(httpLongPollUser, 1);
    }

    [GlobalCleanup]
    public async Task CleanUp()
    {
        await hub.StopAsync(() =>
        {
            foreach (var item in disposables)
            {
                if (!ReferenceEquals(item, workerHostOwner))
                {
                    item.Dispose();
                }
            }
            disposables.Clear();
        });
        await workerHostHub.StopAsync(() =>
        {
            workerHostOwner?.Dispose();
            workerHostOwner = null;
        });
        if (webApp != null)
        {
            await webApp.StopAsync();
            await webApp.DisposeAsync();
        }
    }

    [Benchmark]
    public Task Memory() => SendBatchAsync(memoryUser, Count);

    [Benchmark]
    public Task Worker() => SendBatchAsync(workerUser, Count);

    [Benchmark]
    public Task Tcp() => SendBatchAsync(tcpUser, Count);

    [Benchmark]
    public Task WebSocket() => SendBatchAsync(webSocketUser, Count);

    [Benchmark]
    public Task HttpStream() => SendBatchAsync(httpStreamUser, Count);

    [Benchmark]
    public Task HttpEvents() => SendBatchAsync(httpEventsUser, Count);

    [Benchmark]
    public Task HttpLongPoll() => SendBatchAsync(httpLongPollUser, Count);

    private HttpProvider CreateHttpProvider(HttpMode mode, string path) =>
        new(
            hub,
            new(mode, 16, 32, path),
            transport =>
                _ = new ServiceSide.CalculatorChannel(
                    transport,
                    new Adder(),
                    new ChannelOptions { WithoutHealthCheck = true }
                )
        );

    private Task<UserSide.UserChannel> ConnectHttpAsync(Uri address, HttpMode mode) =>
        PostAsync(() =>
        {
            var driver = new HttpDriver(new ClientHttpOptions(address, mode));
            disposables.Add(driver);
            var owner = Transport.Prepare(hub, driver);
            disposables.Add(owner);
            var user = new UserSide.UserChannel(
                owner.Transport,
                new UserSide.UserRouter(),
                new ChannelOptions { WithoutHealthCheck = true }
            );
            owner.Start();
            return user;
        });

    private Task<T> PostAsync<T>(Func<T> action) => PostAsync(hub, action);

    private static Task<T> PostAsync<T>(Hub target, Func<T> action)
    {
        var source = new TaskCompletionSource<T>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        target.Post(() =>
        {
            try
            {
                source.SetResult(action());
            }
            catch (Exception error)
            {
                source.SetException(error);
            }
        });
        return source.Task;
    }

    private async Task SendBatchAsync(UserSide.UserChannel user, int count)
    {
        if (count == 1)
        {
            var sum = await await PostAsync(() => user.AddAsync(Addition));
            if (sum != 3)
                throw new InvalidOperationException($"unexpected sum {sum}");
            return;
        }
        var tasks = await PostAsync(() =>
        {
            var batch = new Task<long>[count];
            for (var index = 0; index < count; index++)
            {
                batch[index] = user.AddAsync(Addition);
            }
            return batch;
        });
        var results = await Task.WhenAll(tasks);
        for (var index = 0; index < results.Length; index++)
        {
            if (results[index] != 3)
                throw new InvalidOperationException($"unexpected sum {results[index]}");
        }
    }

    private sealed class AsyncLinkDriver : TestDriver
    {
        private readonly Hub hub;
        public AsyncLinkDriver Peer { get; set; } = null!;

        public AsyncLinkDriver(Hub hub) => this.hub = hub;

        public override Submission Submit(byte[] batch, ulong sequence)
        {
            hub.Post(() => Peer.Receiver.Receive(batch));
            return Submission.Untracked;
        }
    }

    private sealed class Adder : ServiceSide.CalculatorRouter
    {
        public override ValueTask<long> HandleAdd(
            ServiceSide.Add message,
            IRequestContext<long> context
        ) => new(message.A + message.B);
    }
}
