using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;

namespace Typeport.Duplex.Bench.Clients;

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class ClientBenchmarks
{
    private static readonly TimeSpan Timeout = TimeSpan.FromSeconds(10);
    private readonly List<Connection> clients = [];
    private ClientServer? server;
    private Connection? background;
    private Task? transfer;
    private volatile bool stopping;

    [ParamsSource(nameof(GetWorkloads))]
    public string Workload { get; set; } = "";

    public IEnumerable<string> GetWorkloads() =>
        Environment.GetEnvironmentVariable("TYPEPORT_BENCH_LOAD") is string load
            ? [load]
            : ["small/1", "small/10", "small/100", "large/10", "unread/10"];

    [GlobalSetup]
    public async Task SetUp()
    {
        var parts = Workload.Split('/');
        var count = int.Parse(parts[1]);
        if (count < 1 || parts[0] is not ("small" or "unread" or "large"))
            throw new ArgumentException($"Invalid client workload: {Workload}");

        using var timeout = new CancellationTokenSource(Timeout);
        try
        {
            var port =
                parts.Length == 3 ? int.Parse(parts[2]) : (server = new ClientServer()).Start();
            for (var index = 0; index < count; index++)
            {
                var client = new Connection();
                clients.Add(client);
                await client.OpenAsync(port, timeout.Token);
            }

            if (parts[0] == "small")
                return;

            background = new Connection();
            await background.OpenAsync(port, timeout.Token);
            if (parts[0] == "unread")
            {
                // 32 MiB of unread replies exceed the capacity of the sockets' buffers.
                var request = background.EncodeLog(ClientServer.LargeReplyRequest);
                for (var index = 0; index < 560; index++)
                    await background.SendAsync(request, timeout.Token);
                return;
            }

            transfer = TransferAsync(background);
        }
        catch
        {
            await CleanUp();
            throw;
        }
    }

    private async Task TransferAsync(Connection client)
    {
        var fragments = client.EncodeLogFragments(new string('a', (4 << 20) - 64));
        while (!stopping)
        {
            using var timeout = new CancellationTokenSource(Timeout);
            foreach (var fragment in fragments)
                await client.SendAsync(fragment, timeout.Token);
            await client.ReceiveProgressAsync(timeout.Token);
        }
    }

    [Benchmark]
    public async Task ExchangeNotifications()
    {
        using var timeout = new CancellationTokenSource(Timeout);
        await Task.WhenAll(clients.Select(client => client.ExchangeAsync(timeout.Token)));
        if (transfer is { IsCompleted: true })
            await transfer;
    }

    [GlobalCleanup]
    public async Task CleanUp()
    {
        if (stopping)
            return;
        stopping = true;
        try
        {
            if (transfer != null)
                await transfer;
        }
        finally
        {
            try
            {
                if (background != null)
                    clients.Add(background);
                await Task.WhenAll(clients.Select(client => client.DisposeAsync().AsTask()));
            }
            finally
            {
                server?.Dispose();
            }
        }
    }
}
