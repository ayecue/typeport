using Typeport.Duplex.Integration;
using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using static Typeport.Duplex.Tests.Pressure.RotationSetup;
using CalculatorChannel = Typeport.Duplex.TestSupport.Calculator.Provider.CalculatorChannel;

namespace Typeport.Duplex.Tests.Pressure;

public class RotationTests
{
    [Fact]
    public void should_rotate_from_ack_to_sibling_before_draining_queued_notifications()
    {
        var hub = new Hub(() => 0);
        var driver = new ControlledDriver();
        var transport = new Transport(hub, driver);
        var calculator = new CalculatorChannel(transport, new Handlers(), Options);
        var tracker = new TrackerChannel(transport, new TrackerRouter(), Options);
        hub.RunReadyWork();
        driver.SentBatches.Clear();
        driver.QueuedBytes = Full;
        for (var index = 0; index < 2; index++)
        {
            calculator.Send(FixtureSetup.CreateProgress(default));
            tracker.Send(new Notice($"notice {index}"));
        }
        transport.Receive(FixtureSetup.CreateOpenBatch());
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        Assert.Equal(1, driver.NotificationRequests);
        var reader = new TestFrames.Reader();
        var sequence = new List<(uint, string)>();
        calculator.OnAck += _ => driver.QueuedBytes = Full;
        tracker.OnAck += _ => driver.QueuedBytes = Full;
        for (var turn = 0; turn < 2; turn++)
        {
            driver.QueuedBytes = 0;
            transport.ResumeWrites();
            hub.RunReadyWork();
            var slice = Assert.Single(reader.Read(Assert.Single(driver.SentBatches)));
            sequence.Add((slice.Channel, Assert.Single(slice.Frames).Split('(')[0]));
            driver.SentBatches.Clear();
        }
        driver.QueuedBytes = 0;
        hub.Post(transport.ResumeWrites);
        hub.RunReadyWork();
        foreach (var slice in driver.SentBatches.SelectMany(reader.Read))
        foreach (var frame in slice.Frames)
            sequence.Add((slice.Channel, frame.Split('(')[0]));
        var a = Calculation.Definition.ChannelId;
        var b = Tracking.Definition.ChannelId;
        Assert.Equal(
            [
                (a, "Ack"),
                (b, "Ack"),
                (a, "Message"),
                (b, "Message"),
                (a, "Message"),
                (b, "Message"),
            ],
            sequence
        );
        Assert.False(transport.Writer.IsWaitingForCapacity);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_reject_a_direct_send_while_a_sibling_waits_even_inside_its_capacity_probe(
        bool inline
    )
    {
        var peers = new Peers(new Hub(() => 0), new Handlers());
        peers.Connect();
        var driver = peers.Receiver;
        var tracker = ConnectTracker(driver);
        driver.QueuedBytes = Full;
        RejectUnknown(driver, tracker, 40);
        driver.QueuedBytes = 0;
        Exception? error = null;
        void Send() =>
            error = Record.Exception(() =>
                peers.Calculator.Send(FixtureSetup.CreateProgress(default))
            );
        if (inline)
            driver.OnCapacity = Send;
        else
            Send();
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.Equal(ErrorCode.Overload, Assert.IsType<ChannelException>(error).Code);
        Assert.StartsWith("Failure(id 40,", Assert.Single(driver.Frames));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_preserve_the_current_turn_when_a_sibling_responds_to_ping(bool reachesLimit)
    {
        var peers = new Peers(new Hub(() => 0), new Handlers());
        peers.Connect();
        var driver = peers.Receiver;
        var tracker = ConnectTracker(driver);
        driver.QueuedBytes = Full;
        RejectUnknown(driver, tracker, 40);
        var channel = Calculation.Definition.ChannelId;
        var connection = peers.Calculator.Connection!.Value;
        driver.Transport.Receive(
            TestFrames.Encode(
                channel,
                Role.Client,
                connection,
                (_, encoder) => encoder.WriteEncodedMessage(100, 41, [])
            )
        );
        driver.QueuedBytes = reachesLimit ? Full - 1 : 0;
        driver.OnCapacity = () => ReceiveControl(peers, new Control(FrameKind.Ping));
        driver.Transport.ResumeWrites();
        driver.Transport.Writer.FlushAll();
        if (reachesLimit)
        {
            Assert.Equal(["Pong"], driver.Frames);
            driver.QueuedBytes = 0;
            driver.Transport.ResumeWrites();
            driver.Transport.Writer.FlushAll();
            Assert.Collection(
                driver.Frames,
                frame => Assert.Equal("Pong", frame),
                frame => Assert.StartsWith("Failure(id 40,", frame),
                frame => Assert.StartsWith("Failure(id 41,", frame)
            );
        }
        else
        {
            Assert.Equal(3, driver.Frames.Count);
            Assert.Contains("Pong", driver.Frames);
            Assert.Contains(driver.Frames, frame => frame.StartsWith("Failure(id 40,"));
            Assert.Contains(driver.Frames, frame => frame.StartsWith("Failure(id 41,"));
        }
        Assert.False(driver.Transport.Writer.IsWaitingForCapacity);
    }

    [Fact]
    public void should_discard_a_pong_if_the_capacity_check_ends_its_session()
    {
        var peers = new Peers(new Hub(() => 0), new Handlers());
        peers.Connect();
        var driver = peers.Receiver;
        var tracker = ConnectTracker(driver);
        driver.QueuedBytes = Full;
        RejectUnknown(driver, tracker, 40);
        driver.QueuedBytes = 0;
        driver.OnCapacity = () =>
        {
            ReceiveControl(
                peers,
                new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel }
            );
            driver.Transport.Receive(FixtureSetup.CreateOpenBatch());
        };
        ReceiveControl(peers, new Control(FrameKind.Ping));
        peers.Hub.RunReadyWork();
        Assert.Equal(["Listen"], driver.Frames);
        Assert.Null(peers.Calculator.Connection);
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.Collection(
            driver.Frames,
            frame => Assert.Equal("Listen", frame),
            frame => Assert.StartsWith("Failure(id 40,", frame),
            frame => Assert.StartsWith("Ack(id 7,", frame)
        );
        Assert.False(driver.Transport.Writer.IsWaitingForCapacity);
    }

    [Fact]
    public void should_preserve_endpoint_order_across_empty_fallback_checks()
    {
        long now = 0;
        var peers = new Peers(new Hub(() => now), new Handlers());
        peers.Connect();
        var driver = peers.Receiver;
        var tracker = ConnectTracker(driver);
        driver.QueuedBytes = Full;
        driver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                peers.Calculator.Connection!.Value,
                (_, encoder) =>
                {
                    for (uint id = 0; id < 6; id += 2)
                        encoder.WriteEncodedMessage(100, id, []);
                }
            )
        );
        for (uint id = 1; id < 6; id += 2)
            RejectUnknown(driver, tracker, id);
        driver.OnSend = () => driver.QueuedBytes = Full;
        for (var id = 0; id < 6; id++)
        {
            now += 10;
            peers.Hub.RunReadyWork();
            Assert.Empty(driver.Frames);
            driver.QueuedBytes = Full - 1;
            now += 10;
            peers.Hub.RunReadyWork();
            Assert.StartsWith($"Failure(id {id},", Assert.Single(driver.Frames));
            driver.Frames.Clear();
        }
        now += 10;
        Assert.False(peers.Hub.RunReadyWork());
    }

    [Fact]
    public void should_recheck_priority_after_a_capacity_callback_registers_a_sibling()
    {
        var peers = new Peers(new Hub(() => 0), new Handlers());
        peers.Connect();
        var driver = peers.Receiver;
        var tracker = ConnectTracker(driver);
        driver.OnCapacity = () =>
        {
            driver.QueuedBytes = Full;
            RejectUnknown(driver, tracker, 41);
            driver.QueuedBytes = 0;
        };
        var error = Assert.Throws<ChannelException>(() =>
            peers.Calculator.Send(FixtureSetup.CreateProgress(default))
        );
        Assert.Equal(ErrorCode.Overload, error.Code);
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.StartsWith("Failure(id 41,", Assert.Single(driver.Frames));
    }

    [Fact]
    public void should_recheck_local_rejections_after_a_notification_capacity_callback()
    {
        var peers = new Peers(new Hub(() => 0), new Handlers());
        peers.Connect();
        var driver = peers.Receiver;
        driver.Remote = null;
        driver.OnCapacity = () =>
        {
            driver.QueuedBytes = Full;
            driver.Transport.Receive(
                TestFrames.Encode(
                    Calculation.Definition.ChannelId,
                    Role.Client,
                    peers.Calculator.Connection!.Value,
                    (_, encoder) => encoder.WriteEncodedMessage(100, 42, [])
                )
            );
            driver.QueuedBytes = 0;
        };
        var error = Assert.Throws<ChannelException>(() =>
            peers.Calculator.Send(FixtureSetup.CreateProgress(default))
        );
        Assert.Equal(ErrorCode.Overload, error.Code);
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.StartsWith("Failure(id 42,", Assert.Single(driver.Frames));
    }

    [Fact]
    public void should_release_a_cancelled_turn_when_the_terminal_response_arrives()
    {
        var peers = new Peers(new Hub(() => 0), new Handlers());
        peers.Connect();
        var driver = peers.Caller;
        var tracker = ConnectTracker(driver);
        using var cancel = new CancellationTokenSource();
        var call = peers.UserChannel.AddAsync(new Add(1, 2), cancel.Token);
        peers.Hub.RunReadyWork();
        driver.Frames.Clear();
        driver.QueuedBytes = Full;
        cancel.Cancel();
        Assert.True(call.IsCanceled);
        driver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Provider,
                peers.UserChannel.Connection!.Value,
                (_, encoder) => encoder.WriteRejection(0, ErrorCode.Cancellation, null)
            )
        );
        driver.QueuedBytes = 0;
        tracker.Send(new Notice("ready"));
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.StartsWith("Message(", Assert.Single(driver.Frames));
    }

    [Fact]
    public void should_count_a_builder_even_though_it_commits_no_bytes()
    {
        var handlers = new Handlers();
        var peers = new Peers(new Hub(() => 0), handlers);
        peers.Connect();
        var driver = peers.Receiver;
        var tracker = ConnectTracker(driver);
        var contexts = new List<IRequestContext<long>>();
        var responses = new TaskCompletionSource<long>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        handlers.OnAdd = context =>
        {
            contexts.Add(context);
            return new ValueTask<long>(responses.Task);
        };
        for (var i = 0; i < 2; i++)
            _ = peers.UserChannel.AddAsync(new Add(1, 2), TestContext.Current.CancellationToken);
        peers.Hub.RunReadyWork();
        Assert.Equal(2, contexts.Count);
        driver.QueuedBytes = Full;
        var builds = new List<int>();
        long Build(int id)
        {
            builds.Add(id);
            return id;
        }
        var first = contexts[0].RespondWith(() => Build(1));
        var second = contexts[1].RespondWith(() => Build(2));
        RejectUnknown(driver, tracker, 42);
        driver.QueuedBytes = Full - 1;
        driver.Transport.ResumeWrites();
        driver.Transport.Writer.FlushAll();
        Assert.StartsWith("Failure(id 42,", Assert.Single(driver.Frames));
        Assert.Equal([1], builds);
        Assert.True(first.IsCompletedSuccessfully);
        Assert.False(second.IsCompleted);
        driver.QueuedBytes = 0;
        driver.Transport.ResumeWrites();
        Assert.Equal([1, 2], builds);
        Assert.True(second.IsCompletedSuccessfully);
        responses.SetResult(3);
        peers.PumpUntil(() => driver.Frames.Count == 3);
        Assert.All(driver.Frames.Skip(1), frame => Assert.StartsWith("ResponseEnd(", frame));
    }

    [Fact]
    public void should_rotate_stream_writes_and_withdraw_a_cancelled_item()
    {
        var peers = new Peers(new Hub(() => 0), new Handlers());
        peers.Connect();
        var driver = peers.Caller;
        var tracker = ConnectTracker(driver);
        using var first = peers.UserChannel.Sum(new Sum(), TestContext.Current.CancellationToken);
        using var second = peers.UserChannel.Sum(new Sum(), TestContext.Current.CancellationToken);
        peers.Hub.RunReadyWork();
        driver.Frames.Clear();
        driver.QueuedBytes = Full;
        var one = first.Writer.WriteAsync(1).AsTask();
        var two = second.Writer.WriteAsync(2).AsTask();
        RejectUnknown(driver, tracker, 43);
        driver.QueuedBytes = Full - 1;
        driver.Transport.ResumeWrites();
        driver.Transport.Writer.FlushAll();
        Assert.True(one.IsCompletedSuccessfully);
        Assert.False(two.IsCompleted);
        driver.QueuedBytes = 0;
        second.Dispose();
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.True(two.IsCanceled);
        Assert.Collection(
            driver.Frames,
            frame => Assert.StartsWith("MessageItem(id 0,", frame),
            frame => Assert.StartsWith("Failure(id 43,", frame),
            frame => Assert.Equal("Cancel(id 1)", frame)
        );
    }
}
