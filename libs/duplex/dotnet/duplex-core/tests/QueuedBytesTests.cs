using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;
using Typeport.Typedef.Core.Values;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public class QueuedBytesTests
{
    private const int MaxBufferedBytes = 16 * 1024 * 1024;
    private const long CapacityRetryMilliseconds = 10;

    private readonly Hub hub;
    private long now;

    public QueuedBytesTests()
    {
        hub = new Hub(() => now);
    }

    [Theory]
    [InlineData(MaxBufferedBytes - 1, false)]
    [InlineData(MaxBufferedBytes, true)]
    public void Should_count_queued_bytes_toward_the_limit(long queuedBytes, bool rejects)
    {
        var driver = new QueuingDriver();
        var channel = Connect(driver);
        driver.QueuedBytes = queuedBytes;

        var error = Record.Exception(() => channel.Send(FixtureSetup.CreateProgress(default)));

        Assert.Equal(rejects, error is ChannelException { Code: ErrorCode.Overload });
    }

    [Fact]
    public void Should_ignore_an_oversized_duplicate_while_the_original_request_is_pending()
    {
        var driver = new QueuingDriver();
        var channel = CreateChannel(driver, maxMessage: 64);
        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        driver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                channel.Connection!.Value,
                (_, encoder) =>
                {
                    encoder.WriteMessage(
                        Add.MessageType.Id,
                        0,
                        writer => AddCodec.Write(writer, new Add(1, 2))
                    );
                    encoder.WriteEncodedMessage(Add.MessageType.Id, 0, new byte[128]);
                }
            )
        );
        hub.RunReadyWork();
        Assert.StartsWith("Failure(id 0, UnhandledMessage", Assert.Single(driver.ReadFrames()));
    }

    [Fact]
    public void Should_keep_running_when_a_reply_or_control_frame_exceeds_the_limit()
    {
        var driver = new QueuingDriver();
        var responder = new Responder();
        var channel = Connect(driver, responder);
        responder.Channel = channel;
        driver.SentBatches.Clear();

        driver.QueuedBytes = MaxBufferedBytes;
        driver.Transport!.Receive(CreateLogBatch(channel));
        driver.Transport!.Receive(CreateControlBatch(channel, new Control(FrameKind.Ping)));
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

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Should_accept_a_connection_only_once_the_ack_can_be_written(bool retriesOpen)
    {
        var driver = new QueuingDriver { QueuedBytes = MaxBufferedBytes };
        var channel = CreateChannel(driver);
        var ackCount = 0;
        channel.OnAck += _ => ackCount++;
        channel.Send(CreateNotification(0));

        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();
        var connectionDuringOverload = channel.Connection;
        var ackCountDuringOverload = ackCount;
        driver.QueuedBytes = 0;
        if (retriesOpen)
        {
            driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        }
        else
        {
            now += CapacityRetryMilliseconds;
        }
        hub.RunReadyWork();
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();

        Assert.Null(connectionDuringOverload);
        Assert.Equal(0, ackCountDuringOverload);
        Assert.Equal(1, ackCount);
        Assert.Equal(["Ack", DescribeNotification(0)], driver.ReadFrames());
    }

    [Fact]
    public void Should_deliver_the_queued_notifications_in_order_after_an_overload()
    {
        var driver = new QueuingDriver
        {
            QueuedBytes = MaxBufferedBytes - 200,
            HasStalledPeer = true,
        };
        var channel = CreateChannel(driver);
        for (var index = 0; index < 10; index++)
        {
            channel.Send(CreateNotification(index));
        }

        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        var framesDuringOverload = driver.ReadFrames();
        var error = Assert.Throws<ChannelException>(() => channel.Send(CreateNotification(10)));
        driver.HasStalledPeer = false;
        driver.QueuedBytes = 0;
        channel.Send(CreateNotification(11));
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(ErrorCode.Overload, error.Code);
        Assert.InRange(framesDuringOverload.Count, 2, 10);
        Assert.Equal(
            ["Ack", .. Enumerable.Range(0, 10).Append(11).Select(DescribeNotification)],
            framesDuringOverload.Concat(driver.ReadFrames())
        );
    }

    [Fact]
    public void Should_queue_notifications_while_the_ack_is_delayed()
    {
        var driver = new QueuingDriver { QueuedBytes = MaxBufferedBytes };
        var channel = CreateChannel(driver);
        channel.Send(CreateNotification(0));

        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        channel.Send(CreateNotification(1));
        driver.QueuedBytes = 0;
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(
            ["Ack", DescribeNotification(0), DescribeNotification(1)],
            driver.ReadFrames()
        );
    }

    [Fact]
    public void Should_reject_a_request_after_an_overload()
    {
        var driver = new QueuingDriver();
        var channel = Connect(driver);
        driver.ReadFrames();
        driver.QueuedBytes = MaxBufferedBytes;

        driver.Transport!.Receive(CreateRequestBatch(channel, exchangeId: 7));
        hub.RunReadyWork();
        var framesDuringOverload = driver.ReadFrames();
        driver.QueuedBytes = 0;
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();

        Assert.Empty(framesDuringOverload);
        Assert.StartsWith("Failure(id 7, UnhandledMessage", Assert.Single(driver.ReadFrames()));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void Should_drop_only_deferred_rejections_above_their_limit(bool rejectAgainBeforeRetry)
    {
        const int MaxDeferredRejections = 16_384;
        var driver = new QueuingDriver();
        var channel = Connect(driver);
        driver.ReadFrames();
        driver.QueuedBytes = MaxBufferedBytes;

        for (var exchangeId = 0u; exchangeId <= MaxDeferredRejections; exchangeId++)
        {
            driver.Transport!.Receive(CreateRequestBatch(channel, exchangeId));
        }
        hub.RunReadyWork();
        driver.QueuedBytes = 0;
        if (rejectAgainBeforeRetry)
        {
            driver.Transport!.Receive(CreateRequestBatch(channel, MaxDeferredRejections + 1));
        }
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();
        var frames = driver.ReadFrames();

        Assert.Equal(MaxDeferredRejections + (rejectAgainBeforeRetry ? 1 : 0), frames.Count);
        Assert.StartsWith(
            $"Failure(id {MaxDeferredRejections - 1},",
            frames[MaxDeferredRejections - 1]
        );
    }

    [Fact]
    public void Should_skip_a_queued_notification_that_exceeds_the_message_limit()
    {
        var driver = new QueuingDriver();
        var channel = CreateChannel(driver, maxMessage: 1024);
        channel.Send(CreateNotification(0));
        channel.Send(FixtureSetup.CreateProgress(new Optional<string?>(new string('x', 2048))));
        channel.Send(CreateNotification(1));

        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();

        Assert.Equal(
            ["Ack", DescribeNotification(0), DescribeNotification(1)],
            driver.ReadFrames()
        );
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Should_discard_pending_work_when_a_new_session_reuses_an_exchange_id(
        bool reuseConnectionId
    )
    {
        var driver = new QueuingDriver();
        var logs = new List<string>();
        var channel = Connect(driver, new FixtureSetup.Logger(logs));
        var connection = channel.Connection!.Value;
        driver.ReadFrames();
        var transport = driver.Transport!;
        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                connection,
                (_, encoder) =>
                {
                    for (var index = 0; index < 1025; index++)
                    {
                        encoder.WriteMessage(
                            Log.MessageType.Id,
                            null,
                            writer => LogCodec.Write(writer, new Log("previous"))
                        );
                    }
                    encoder.WriteEncodedMessage(Add.MessageType.Id, 7, []);
                }
            )
        );
        Assert.Equal(1024, logs.Count);
        transport.Receive(
            CreateControlBatch(
                channel,
                new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel }
            )
        );
        if (!reuseConnectionId)
            driver.RandomBytes[0] = 1;
        transport.Receive(FixtureSetup.CreateOpenBatch());
        Assert.Equal(reuseConnectionId, connection == channel.Connection);
        transport.Receive(CreateRequestBatch(channel, 7));
        hub.RunReadyWork();
        var frames = driver.ReadFrames();
        Assert.Equal(1024, logs.Count);
        Assert.StartsWith(
            "Failure(id 7, UnhandledMessage",
            Assert.Single(frames, frame => frame.StartsWith("Failure"))
        );
    }

    [Fact]
    public void Should_discard_the_queued_notifications_with_their_connection()
    {
        var driver = new QueuingDriver
        {
            QueuedBytes = MaxBufferedBytes - 1,
            HasStalledPeer = true,
        };
        var channel = CreateChannel(driver);
        channel.Send(CreateNotification(0));
        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        var framesDuringOverload = driver.ReadFrames();

        driver.Transport!.Receive(
            CreateControlBatch(
                channel,
                new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel }
            )
        );
        driver.HasStalledPeer = false;
        driver.QueuedBytes = 0;
        channel.Send(CreateNotification(1));
        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();

        Assert.Equal(["Ack"], framesDuringOverload);
        Assert.Equal(["Ack", DescribeNotification(1)], driver.ReadFrames());
    }

    private static Progress CreateNotification(int index) =>
        FixtureSetup.CreateProgress(new Optional<string?>($"notification {index}"));

    private static string DescribeNotification(int index)
    {
        var body = FixtureSetup.EncodeToHex(writer =>
            ProgressCodec.Write(writer, CreateNotification(index))
        );
        return $"Message(type {Progress.MessageType.Id}, id none, body {body})";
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

    private static byte[] CreateRequestBatch(CalculatorChannel channel, uint exchangeId) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            channel.Connection!.Value,
            (_, encoder) =>
            {
                var body = new BinaryWriter();
                AddCodec.Write(body, new Add(1, 2));
                encoder.WriteEncodedMessage(Add.MessageType.Id, exchangeId, body.ToArray());
            }
        );

    private static byte[] CreateControlBatch(CalculatorChannel channel, Control control) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            channel.Connection!.Value,
            (_, encoder) => encoder.WriteControl(control)
        );

    private CalculatorChannel CreateChannel(
        QueuingDriver driver,
        CalculatorRouter? router = null,
        long? maxMessage = null
    )
    {
        driver.Transport = new Transport(hub, driver);
        return new CalculatorChannel(
            driver.Transport,
            router ?? new FixtureSetup.Logger([]),
            new ChannelOptions { WithoutHealthCheck = true, MaxMessage = maxMessage }
        );
    }

    private CalculatorChannel Connect(QueuingDriver driver, CalculatorRouter? router = null)
    {
        var channel = CreateChannel(driver, router);
        hub.RunReadyWork();
        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        return channel;
    }

    private sealed class QueuingDriver : IQueuingDriver
    {
        private readonly TestFrames.Reader reader = new();

        public string Name => "memory";

        public Transport? Transport { get; set; }

        public long QueuedBytes { get; set; }

        public List<byte[]> SentBatches { get; } = new();

        /// <summary>Counts the sent batches as queued.</summary>
        public bool HasStalledPeer { get; set; }

        public void Send(byte[] batch)
        {
            SentBatches.Add(batch);
            if (HasStalledPeer)
            {
                QueuedBytes += batch.Length;
            }
        }

        /// <summary>Omits the frames without a role in these tests and the fields of an ack.</summary>
        public List<string> ReadFrames()
        {
            var frames = SentBatches
                .SelectMany(reader.Read)
                .SelectMany(batch => batch.Frames)
                .Where(frame => frame != "Listen")
                .Select(frame => frame.StartsWith("Ack(") ? "Ack" : frame)
                .ToList();
            SentBatches.Clear();
            return frames;
        }

        public byte[] RandomBytes { get; } = new byte[16];

        public byte[] GetRandomBytes() => RandomBytes;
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
