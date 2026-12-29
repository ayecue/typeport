using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Bench;

/// <summary>Notifications through a channel, without a socket.</summary>
[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class ChannelBenchmarks
{
    private static readonly Progress Update = new(
        Phase.Active,
        0.5,
        [],
        new Dictionary<string, uint> { ["done"] = 12 }
    );

    private readonly Hub hub = new(() => 0);
    private readonly DiscardingDriver driver = new();
    private readonly LogCounter logs = new();
    private Transport transport = null!;
    private CalculatorChannel channel = null!;
    private byte[] smallBatch = [];
    private byte[] manySmall = [];
    private byte[][] largeFragments = [];

    [GlobalSetup]
    public void SetUp()
    {
        var owner = Transport.Prepare(hub, driver);
        transport = owner.Transport;
        channel = new CalculatorChannel(
            transport,
            logs,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        owner.Start();
        hub.RunReadyWork();
        FragmentSetup.Open(transport, Calculation.Definition);
        hub.RunReadyWork();
        smallBatch = ClientFrameCodec.EncodeLogs(FragmentSetup.Connection, "a short log line", 1);
        manySmall = ClientFrameCodec.EncodeLogs(FragmentSetup.Connection, "a short log line", 100);
        largeFragments = ClientFrameCodec.EncodeFragments(
            FragmentSetup.Connection,
            new string('a', 1 << 20)
        );
        ReceiveOne();
        ReceiveHundred();
        ReceiveMebibyte();
        if (logs.Count != 102)
        {
            throw new InvalidOperationException($"received {logs.Count} of 102 logs");
        }
    }

    [Benchmark]
    public void ReceiveOne()
    {
        var target = logs.Count + 1;
        driver.Receiver.Receive(smallBatch);
        CompleteDispatch(target);
    }

    [Benchmark]
    public void ReceiveHundred()
    {
        var target = logs.Count + 100;
        driver.Receiver.Receive(manySmall);
        CompleteDispatch(target);
    }

    [Benchmark]
    public void ReceiveMebibyte()
    {
        var target = logs.Count + 1;
        foreach (var fragment in largeFragments)
        {
            driver.Receiver.Receive(fragment);
        }
        CompleteDispatch(target);
    }

    private void CompleteDispatch(int target)
    {
        // A cold handler or a long batch can exhaust the dispatch deadline.
        if (logs.Count == target)
            return;
        hub.RunReadyWork();
        if (logs.Count != target)
            throw new InvalidOperationException($"received {logs.Count} of {target} logs");
    }

    [Benchmark]
    public void SendOne()
    {
        channel.Send(Update);
        hub.RunReadyWork();
    }

    [Benchmark]
    public void SendHundred()
    {
        for (var index = 0; index < 100; index++)
        {
            channel.Send(Update);
        }
        hub.RunReadyWork();
    }

    private sealed class DiscardingDriver : TestDriver
    {
        public override string Name => "discard";
    }

    private sealed class LogCounter : CalculatorRouter
    {
        public int Count { get; private set; }

        public override void HandleLog(Log message) => Count++;
    }
}
