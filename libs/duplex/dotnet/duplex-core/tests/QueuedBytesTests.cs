using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public class QueuedBytesTests
{
    private const int MaxBufferedBytes = 16 * 1024 * 1024;

    [Theory]
    [InlineData(MaxBufferedBytes - 1, false)]
    [InlineData(MaxBufferedBytes, true)]
    public void Should_count_queued_bytes_toward_the_limit(long queuedBytes, bool rejects)
    {
        var driver = new QueuingDriver();
        var hub = new Hub();
        var channel = Connect(hub, driver, new FixtureSetup.Logger([]));
        driver.QueuedBytes = queuedBytes;

        var error = Record.Exception(() => channel.Send(FixtureSetup.CreateProgress(default)));

        Assert.Equal(rejects, error is ChannelException { Code: ErrorCode.Overload });
    }

    [Fact]
    public void Should_keep_running_when_a_reply_or_control_frame_exceeds_the_limit()
    {
        var driver = new QueuingDriver();
        var hub = new Hub();
        var responder = new Responder();
        var channel = Connect(hub, driver, responder);
        responder.Channel = channel;
        driver.SentBatches.Clear();

        driver.QueuedBytes = MaxBufferedBytes;
        driver.Transport!.Receive(CreateLogBatch(channel));
        driver.Transport!.Receive(CreatePingBatch(channel));
        hub.RunReadyWork();
        var rejectedCount = driver.SentBatches.Count;
        driver.QueuedBytes = 0;
        driver.Transport!.Receive(CreateLogBatch(channel));
        hub.RunReadyWork();

        Assert.Equal(0, rejectedCount);
        Assert.Equal(2, responder.LogCount);
        Assert.Single(driver.SentBatches);
        Assert.Null(channel.CloseReason);
    }

    private static byte[] CreateLogBatch(CalculatorChannel channel) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            channel.Connection!.Value,
            (_, encoder) =>
            {
                var body = new BinaryWriter();
                LogCodec.Write(body, new Log("adding"));
                encoder.WriteEncodedMessage(Log.MessageType.Id, null, body.ToArray());
            }
        );

    private static byte[] CreatePingBatch(CalculatorChannel channel) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            channel.Connection!.Value,
            (_, encoder) => encoder.WriteControl(new Control(FrameKind.Ping))
        );

    private static CalculatorChannel Connect(Hub hub, QueuingDriver driver, CalculatorRouter router)
    {
        var transport = new Transport(hub, driver);
        var channel = new CalculatorChannel(
            transport,
            router,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        driver.Transport = transport;
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        return channel;
    }

    private sealed class QueuingDriver : IQueuingDriver
    {
        public string Name => "memory";

        public Transport? Transport { get; set; }

        public long QueuedBytes { get; set; }

        public List<byte[]> SentBatches { get; } = new();

        public void Send(byte[] batch) => SentBatches.Add(batch);

        public byte[] GetRandomBytes() => new byte[16];
    }

    private sealed class Responder : CalculatorRouter
    {
        public CalculatorChannel? Channel { get; set; }

        public int LogCount { get; private set; }

        public override void HandleLog(Log message)
        {
            LogCount++;
            Channel!.Send(FixtureSetup.CreateProgress(default));
        }
    }
}
