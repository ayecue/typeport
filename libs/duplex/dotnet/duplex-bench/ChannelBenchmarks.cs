using BenchmarkDotNet.Attributes;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;

namespace Typeport.Duplex.Bench;

/// <summary>Notifications through a channel, without a socket.</summary>
[MemoryDiagnoser]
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
        transport = new Transport(hub, driver);
        channel = new CalculatorChannel(
            transport,
            logs,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        FragmentSetup.Open(transport, Calculation.Definition);
        hub.RunReadyWork();
        smallBatch = ClientFrames.EncodeLogs(FragmentSetup.Connection, "a short log line", 1);
        manySmall = ClientFrames.EncodeLogs(FragmentSetup.Connection, "a short log line", 100);
        largeFragments = ClientFrames.EncodeFragments(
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
    public void ReceiveOne() => transport.Receive(smallBatch);

    [Benchmark]
    public void ReceiveHundred() => transport.Receive(manySmall);

    [Benchmark]
    public void ReceiveMebibyte()
    {
        foreach (var fragment in largeFragments)
        {
            transport.Receive(fragment);
        }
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

    private sealed class DiscardingDriver : IDriver
    {
        public string Name => "discard";

        public void Send(byte[] batch) { }

        public byte[] GetRandomBytes() => new byte[16];
    }

    private sealed class LogCounter : CalculatorRouter
    {
        public int Count { get; private set; }

        public override void HandleLog(Log message) => Count++;
    }
}
