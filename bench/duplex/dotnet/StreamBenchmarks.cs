using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Typeport.Duplex.TestSupport;
using ServiceSide = Typeport.Duplex.TestSupport.Calculator.Provider;
using UserSide = Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Bench;

/// <summary>Request and response streaming benchmarks over an in-memory hub pair.</summary>
[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class StreamBenchmarks
{
    private const uint ItemCount = 1000;

    private Hub hub = null!;
    private PreparedTransport clientOwner = null!;
    private PreparedTransport providerOwner = null!;
    private UserSide.UserChannel user = null!;
    private ServiceSide.CalculatorChannel calculator = null!;

    [GlobalSetup]
    public void SetUp()
    {
        hub = new Hub();
        hub.Start();
        var ready = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        hub.Post(() =>
        {
            var clientDriver = new AsyncLinkDriver(hub);
            var providerDriver = new AsyncLinkDriver(hub);
            clientDriver.Peer = providerDriver;
            providerDriver.Peer = clientDriver;
            clientOwner = Transport.Prepare(hub, clientDriver);
            providerOwner = Transport.Prepare(hub, providerDriver);
            user = new UserSide.UserChannel(
                clientOwner.Transport,
                new UserSide.UserRouter(),
                new ChannelOptions { WithoutHealthCheck = true }
            );
            calculator = new ServiceSide.CalculatorChannel(
                providerOwner.Transport,
                new StreamHandler(),
                new ChannelOptions { WithoutHealthCheck = true }
            );
            providerOwner.Start();
            clientOwner.Start();
            ready.SetResult();
        });
        ready.Task.GetAwaiter().GetResult();
        ResponseStreamThousand().GetAwaiter().GetResult();
        RequestStreamThousand().GetAwaiter().GetResult();
    }

    [GlobalCleanup]
    public void CleanUp()
    {
        hub.StopAsync(() =>
            {
                clientOwner.Dispose();
                providerOwner.Dispose();
            })
            .GetAwaiter()
            .GetResult();
    }

    [Benchmark]
    public async Task<ulong> ResponseStreamThousand()
    {
        using var download = await PostAsync(() => user.Count(new UserSide.Count(ItemCount)));
        await download.Start;
        var sum = 0UL;
        while (true)
        {
            var item = await download.ReadAsync();
            if (!item.HasValue)
                break;
            sum += item.Value;
        }
        var total = await download.Result;
        if (sum != total)
            throw new InvalidOperationException($"mismatched stream sum {sum} != {total}");
        return total;
    }

    [Benchmark]
    public async Task<long> RequestStreamThousand()
    {
        using var upload = await PostAsync(() => user.Sum(new UserSide.Sum()));
        for (var value = 1L; value <= ItemCount; value++)
        {
            await upload.Writer.WriteAsync(value);
        }
        await upload.Writer.FinishAsync(default);
        var total = await upload.Result;
        if (total != (long)ItemCount * (ItemCount + 1) / 2)
            throw new InvalidOperationException($"unexpected stream sum {total}");
        return total;
    }

    private Task<T> PostAsync<T>(Func<T> action)
    {
        var source = new TaskCompletionSource<T>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        hub.Post(() =>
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

    private sealed class StreamHandler : ServiceSide.CalculatorRouter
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

        public override async ValueTask<long> HandleSum(
            ServiceSide.Sum message,
            IRequestContext<long> context,
            IStreamReader<long, Unit> reader
        )
        {
            var sum = 0L;
            while (true)
            {
                var item = await reader.ReadAsync();
                if (!item.HasValue)
                    break;
                sum += item.Value;
            }
            return sum;
        }
    }
}
