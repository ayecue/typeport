using System.Text.Json.Nodes;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using Typeport.Typedef.Core.Values;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public class QueuedBytesTests : QueuedBytesSetup
{
    [Fact]
    public void should_rotate_registered_strategies()
    {
        var driver = new QueuingDriver();
        var tracker = ConnectTracker(driver);
        driver.ReadFrames();
        var transport = driver.Transport!;
        var first = transport.RegisterStrategy(new FirstValue());
        var limits = new SnapshotLimits(3, 240, 80);
        var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
        var options = new SnapshotOptions(limits, 100);
        tracker.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        tracker.BindDelivery<SnapshotStrategy, SnapshotOptions>(Status.MessageType, options);
        Assert.Throws<ChannelException>(() =>
            tracker.BindDelivery<SnapshotStrategy, SnapshotOptions>(Location.MessageType, options)
        );
        var location = new Location(0, 0, 1);
        tracker.SubmitDelivery(location);
        Assert.Throws<ChannelException>(() => tracker.SubmitDelivery(location));
        tracker.SubmitDelivery(CreateStatus(1, 2));
        tracker.SubmitDelivery(CreateStatus(2, 2));
        tracker.FlushDelivery();
        hub.RunReadyWork();
        var frames = driver.ReadFrames();
        Assert.Equal(2, frames.Count);
        Assert.Equal(DescribeStatus(CreateStatus(2, 2)), frames[1]);
        Assert.Equal(1, first.Committed);
        Assert.Equal(1, snapshots.GetStats().Replaced);
    }

    [Fact]
    public void should_reject_foreign_handles_and_expire_selection_callbacks()
    {
        var driver = new QueuingDriver();
        var tracker = ConnectTracker(driver);
        driver.ReadFrames();
        var transport = driver.Transport!;
        var first = transport.RegisterStrategy(new FirstValue());
        transport.RegisterStrategy(new ForeignReplacement(first));
        tracker.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        tracker.BindDelivery<ForeignReplacement, int>(Status.MessageType, 80);
        var location = new Location(0, 0, 1);
        tracker.SubmitDelivery(location);
        Assert.Throws<ChannelException>(() => tracker.SubmitDelivery(CreateStatus(1, 1)));
        hub.RunReadyWork();
        var include = first.LastSelection!;
        tracker.SubmitDelivery(location);
        Assert.Equal(Selection.Full, include(first.Pending!));
        hub.RunReadyWork();
        Assert.Equal(2, first.Committed);
        Assert.Equal(2, driver.ReadFrames().Count);
    }

    [Fact]
    public void should_match_delivery_trace()
    {
        var path = Path.Combine(Scenario.Fixtures, "delivery.json");
        var driver = new QueuingDriver();
        var channel = ConnectTracker(driver);
        driver.ReadFrames();
        var limits = new SnapshotLimits(3, 240, 80);
        var snapshots = driver.Transport!.RegisterStrategy(new SnapshotStrategy(limits));
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100)
        );
        var messages = new Dictionary<int, Status>();
        void Submit(JsonArray pairs)
        {
            foreach (var pair in pairs)
            {
                var key = pair![0]!.GetValue<uint>();
                var value = pair[1]!.GetValue<int>();
                messages[value] = CreateStatus(value, key);
                channel.SubmitDelivery(messages[value]);
            }
        }
        foreach (var turn in JsonNode.Parse(File.ReadAllText(path))!.AsArray())
        {
            Submit(turn!["submissions"]!.AsArray());
            if (turn["prompt"] is { } prompt)
            {
                var value = prompt.GetValue<int>();
                messages[value] = CreateStatus(value, 0);
                channel.SendPrompt(messages[value]);
            }
            if (turn["flush"]?.GetValue<bool>() == true)
                channel.FlushDelivery();
            if (turn["afterFlush"] is JsonArray pairs)
                Submit(pairs);
            hub.RunReadyWork();
            var referenceValues = turn["expected"]!
                .AsArray()
                .Select(value => DescribeStatus(messages[value!.GetValue<int>()]));
            Assert.Equal(referenceValues, driver.ReadFrames());
        }
    }

    [Fact]
    public void should_replace_pending_snapshots()
    {
        var driver = new QueuingDriver();
        var channel = ConnectTracker(driver);
        driver.ReadFrames();
        var limits = new SnapshotLimits(3, 240, 80);
        var options = new SnapshotOptions(limits, 100);
        var transport = driver.Transport!;
        channel.FlushDelivery();
        Assert.False(channel.InvalidateDelivery(Status.MessageType, 1));
        Assert.Throws<ChannelException>(() =>
            channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(Status.MessageType, options)
        );
        var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(Status.MessageType, options);
        Assert.Throws<ChannelException>(() =>
            channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(Notice.MessageType, options)
        );
        var before = snapshots.GetStats();
        Assert.Equal(DeliveryStatus.Stored, channel.SubmitDelivery(CreateStatus(1, 1)));
        Assert.Equal(0, before.PendingKeys);
        channel.SubmitDelivery(CreateStatus(2, 2));
        var invalid = new Status("", 2);
        Assert.Throws<ChannelException>(() => channel.SubmitDelivery(invalid));
        channel.FlushDelivery();
        driver.QueuedBytes = MaxBufferedBytes;
        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);
        Assert.Equal(DeliveryStatus.Replaced, channel.SubmitDelivery(CreateStatus(3, 1)));
        driver.QueuedBytes = 0;
        Assert.Throws<ChannelException>(() =>
            channel.SubmitDelivery(new Status(new string('x', 90), 1))
        );
        channel.SubmitDelivery(CreateStatus(4, 3));
        Assert.Throws<ChannelException>(() => channel.SubmitDelivery(CreateStatus(5, 4)));
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();
        Assert.Equal(
            [DescribeStatus(CreateStatus(3, 1)), DescribeStatus(CreateStatus(2, 2))],
            driver.ReadFrames()
        );
        Assert.True(channel.InvalidateDelivery(Status.MessageType, 3));
        var stats = snapshots.GetStats();
        Assert.Equal(
            (0, 0, 2L, 1L, 1L),
            (
                stats.PendingKeys,
                stats.PendingBytes,
                stats.Committed,
                stats.Replaced,
                stats.Invalidated
            )
        );
    }

    [Fact]
    public void should_reset_snapshot_bindings_on_connection_id_reuse()
    {
        var driver = new QueuingDriver();
        var channel = ConnectTracker(driver);
        driver.ReadFrames();
        var limits = new SnapshotLimits(3, 240, 80);
        var options = new SnapshotOptions(limits, 100);
        var transport = driver.Transport!;
        var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(Status.MessageType, options);
        channel.SubmitDelivery(CreateStatus(1, 1));
        var previous = channel.Connection;
        transport.Receive(
            TestFrames.Encode(
                Tracking.Definition.ChannelId,
                Role.Client,
                channel.Connection!.Value,
                (_, encoder) =>
                    encoder.WriteControl(
                        new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel }
                    )
            )
        );
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        hub.RunReadyWork();
        Assert.Equal(previous, channel.Connection);
        Assert.Equal(1, snapshots.GetStats().Invalidated);
        Assert.Throws<ChannelException>(() => channel.SubmitDelivery(CreateStatus(2, 1)));
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(Status.MessageType, options);
        Assert.Equal(DeliveryStatus.Stored, channel.SubmitDelivery(CreateStatus(3, 1)));
        channel.FlushDelivery();
        hub.RunReadyWork();
        Assert.Equal(["Ack", DescribeStatus(CreateStatus(3, 1))], driver.ReadFrames());
    }

    [Fact]
    public void should_preserve_committed_snapshot_fragments()
    {
        var driver = new QueuingDriver();
        var channel = ConnectTracker(driver);
        driver.ReadFrames();
        var limits = new SnapshotLimits(3, 512000, 256000);
        var transport = driver.Transport!;
        var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100)
        );
        var large = new Status(new string('a', 200000), 1);
        channel.SubmitDelivery(large);
        channel.SubmitDelivery(CreateStatus(2, 2));
        channel.FlushDelivery();
        transport.Writer.Flush();
        Assert.Single(driver.SentBatches);
        Assert.Equal(1, snapshots.GetStats().Committed);
        Assert.Equal(DeliveryStatus.Stored, channel.SubmitDelivery(CreateStatus(3, 1)));
        channel.FlushDelivery();
        channel.SendPrompt(CreateStatus(1));
        hub.RunReadyWork();
        var baseline = new QueuingDriver();
        var baselineChannel = ConnectTracker(baseline);
        baseline.ReadFrames();
        baselineChannel.Send(large);
        baselineChannel.SendPrompt(CreateStatus(1));
        hub.RunReadyWork();
        baselineChannel.Send(CreateStatus(2, 2));
        baselineChannel.Send(CreateStatus(3, 1));
        hub.RunReadyWork();
        Assert.Equal(baseline.SentBatches, driver.SentBatches);
        Assert.Equal(0, snapshots.GetStats().PendingBytes);
    }

    [Fact]
    public void should_reject_a_stale_replacement()
    {
        var driver = new QueuingDriver();
        var channel = ConnectTracker(driver);
        driver.ReadFrames();
        var limits = new SnapshotLimits(3, 240, 80);
        var transport = driver.Transport!;
        var nested = false;
        var snapshots = transport.RegisterStrategy(
            new SnapshotStrategy(
                limits,
                update =>
                {
                    if (update.Previous != null && !nested)
                    {
                        nested = true;
                        channel.SubmitDelivery(CreateStatus(2, 1));
                    }
                    return Strategy.Snapshot.Propose(update);
                }
            )
        );
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100)
        );
        channel.SubmitDelivery(CreateStatus(1, 1));
        Assert.Throws<ChannelException>(() => channel.SubmitDelivery(CreateStatus(3, 1)));
        Assert.Equal(1, snapshots.GetStats().Replaced);
        channel.FlushDelivery();
        hub.RunReadyWork();
        Assert.Equal([DescribeStatus(CreateStatus(2, 1))], driver.ReadFrames());
    }

    [Fact]
    public void should_schedule_snapshots_during_ordered_writes()
    {
        var driver = new QueuingDriver();
        var channel = ConnectTracker(driver);
        driver.ReadFrames();
        var limits = new SnapshotLimits(3, 240, 80);
        var transport = driver.Transport!;
        var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100)
        );
        channel.Send(CreateStatus(1));
        channel.SubmitDelivery(CreateStatus(2, 1));
        channel.FlushDelivery();
        for (var i = 0; i < 8; i++)
        {
            channel.Send(CreateStatus(3));
            transport.Writer.Flush();
        }
        var frames = driver.ReadFrames();
        Assert.Equal(DescribeStatus(CreateStatus(1)), frames[0]);
        Assert.Contains(DescribeStatus(CreateStatus(2, 1)), frames);
    }

    [Fact]
    public void should_preserve_snapshot_ordering_boundaries()
    {
        var driver = new QueuingDriver();
        var channel = ConnectTracker(driver);
        var limits = new SnapshotLimits(3, 240, 80);
        var transport = driver.Transport!;
        var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100)
        );
        channel.Send(CreateStatus(0));
        for (uint key = 0; key < 3; key++)
            channel.SubmitDelivery(CreateStatus(1, key));
        channel.FlushDelivery();
        for (var i = 0; i < 6; i++)
        {
            transport.Writer.Flush();
            channel.Send(CreateStatus(2));
        }
        Assert.Equal(3, snapshots.GetStats().Committed);
    }

    [Fact]
    public void should_expire_blocked_snapshots()
    {
        var driver = new QueuingDriver();
        var channel = ConnectTracker(driver);
        driver.ReadFrames();
        var limits = new SnapshotLimits(3, 160, 80);
        var snapshots = driver.Transport!.RegisterStrategy(new SnapshotStrategy(limits));
        channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100, 40)
        );
        channel.SubmitDelivery(CreateStatus(1, 1));
        now += 30;
        channel.SubmitDelivery(CreateStatus(2, 1));
        now += 10;
        hub.RunReadyWork();
        Assert.Equal([DescribeStatus(CreateStatus(2, 1))], driver.ReadFrames());
        channel.SubmitDelivery(CreateStatus(3, 1));
        driver.QueuedBytes = MaxBufferedBytes;
        now += 100;
        hub.RunReadyWork();
        Assert.Equal(1, snapshots.GetStats().Expired);
        Assert.Empty(driver.SentBatches);
        driver.QueuedBytes = MaxBufferedBytes - 1;
        Assert.True(driver.Transport.Writer.HasCapacity());
    }

    [Fact]
    public void should_limit_delivery_turns()
    {
        var driver = new QueuingDriver();
        var tracker = ConnectTracker(driver);
        driver.ReadFrames();
        var transport = driver.Transport!;
        var limits = new SnapshotLimits(1025, 65536, 80);
        transport.RegisterStrategy(new SnapshotStrategy(limits));
        transport.RegisterStrategy(new FirstValue());
        tracker.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            new SnapshotOptions(limits, 100)
        );
        tracker.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        for (uint key = 0; key < 1025; key++)
            tracker.SubmitDelivery(CreateStatus(0, key));
        tracker.SubmitDelivery(new Location(0, 0, 1));
        tracker.FlushDelivery();
        hub.RunReadyWork();
        var frames = driver.ReadFrames();
        Assert.Equal(1026, frames.Count);
        Assert.StartsWith($"Message(type {Location.MessageType.Id},", frames[1024]);
        Assert.Equal(DescribeStatus(CreateStatus(0, 1024)), frames[1025]);
    }

    [Fact]
    public void should_use_the_declared_key_after_flattening()
    {
        var driver = new QueuingDriver();
        var tracker = ConnectTracker(driver);
        var limits = new SnapshotLimits(3, 240, 80);
        var snapshots = driver.Transport!.RegisterStrategy(new SnapshotStrategy(limits));
        tracker.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Location.MessageType,
            new SnapshotOptions(limits, 100)
        );
        Assert.Equal(DeliveryStatus.Stored, tracker.SubmitDelivery(new Location(5, 9, 1)));
        Assert.Equal(DeliveryStatus.Stored, tracker.SubmitDelivery(new Location(6, 9, 2)));
        Assert.Equal(DeliveryStatus.Replaced, tracker.SubmitDelivery(new Location(5, 10, 1)));
        Assert.True(tracker.InvalidateDelivery(Location.MessageType, 1));
        Assert.True(tracker.InvalidateDelivery(Location.MessageType, 2));
    }

    [Fact]
    public void should_reject_snapshot_bindings_for_older_peers()
    {
        var driver = new QueuingDriver();
        var tracker = ConnectTracker(driver, 0);
        var limits = new SnapshotLimits(3, 240, 80);
        var snapshots = driver.Transport!.RegisterStrategy(new SnapshotStrategy(limits));
        Assert.NotNull(tracker.Connection);
        Assert.Throws<ChannelException>(() =>
            tracker.BindDelivery<SnapshotStrategy, SnapshotOptions>(
                Status.MessageType,
                new SnapshotOptions(limits, 100)
            )
        );
        Assert.False(tracker.InvalidateDelivery(Status.MessageType, 1));
        driver.ReadFrames();
        tracker.SendPrompt(new Notice("ready"));
        Assert.Single(driver.ReadFrames());
    }

    [Fact]
    public void should_coalesce_prompt_flushes()
    {
        var driver = new QueuingDriver();
        var channel = Connect(driver);
        driver.ReadFrames();
        channel.Send(CreateNotification(1));
        Assert.Empty(driver.SentBatches);
        channel.SendPrompt(CreateNotification(2));
        channel.SendPrompt(CreateNotification(3));
        Assert.Equal([DescribeNotification(1), DescribeNotification(2)], driver.ReadFrames());
        hub.RunReadyWork();
        Assert.Equal([DescribeNotification(3)], driver.ReadFrames());
        driver.QueuedBytes = MaxBufferedBytes;
        var error = Assert.Throws<ChannelException>(() =>
            channel.SendPrompt(CreateNotification(4))
        );
        Assert.Equal(ErrorCode.Overload, error.Code);
    }

    [Theory]
    [InlineData(MaxBufferedBytes - 1, false)]
    [InlineData(MaxBufferedBytes, true)]
    public void should_count_queued_bytes_toward_the_limit(long queuedBytes, bool rejects)
    {
        var driver = new QueuingDriver();
        var channel = Connect(driver);
        driver.QueuedBytes = queuedBytes;

        var error = Record.Exception(() => channel.Send(FixtureSetup.CreateProgress(default)));

        Assert.Equal(rejects, error is ChannelException { Code: ErrorCode.Overload });
    }

    [Fact]
    public void should_ignore_an_oversized_duplicate_while_the_original_request_is_pending()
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
    public void should_resume_after_reply_and_control_backpressure()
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
    public void should_accept_a_connection_only_once_the_ack_can_be_written(bool retriesOpen)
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
    public void should_deliver_the_queued_notifications_in_order_after_an_overload()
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
    public void should_queue_notifications_while_the_ack_is_delayed()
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
    public void should_reject_a_request_after_an_overload()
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
    public void should_drain_exactly_the_rejection_limit_before_an_immediate_reply(
        bool rejectAgainBeforeRetry
    )
    {
        const int MaxDeferredRejections = 16_384;
        var driver = new QueuingDriver();
        var channel = Connect(driver);
        driver.ReadFrames();
        driver.QueuedBytes = MaxBufferedBytes;

        driver.Transport!.Receive(CreateUnknownRequests(channel, 0, MaxDeferredRejections));
        hub.RunReadyWork();
        driver.QueuedBytes = 0;
        if (rejectAgainBeforeRetry)
        {
            driver.Transport.Receive(CreateUnknownRequests(channel, MaxDeferredRejections + 1, 1));
            hub.RunReadyWork();
            Assert.NotEmpty(driver.SentBatches);
        }
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();
        var frames = driver.ReadFrames();

        Assert.Equal(MaxDeferredRejections + (rejectAgainBeforeRetry ? 1 : 0), frames.Count);
        Assert.StartsWith(
            $"Failure(id {MaxDeferredRejections - 1},",
            frames[MaxDeferredRejections - 1]
        );
        Assert.Null(channel.CloseReason);
        if (rejectAgainBeforeRetry)
            Assert.StartsWith($"Failure(id {MaxDeferredRejections + 1},", frames[^1]);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_delay_detach_until_overload_close(bool disconnect)
    {
        var driver = new QueuingDriver();
        var channel = Connect(driver);
        var transport = driver.Transport!;
        var otherChannel = new TrackerChannel(
            transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        hub.RunReadyWork();
        driver.ReadFrames();
        Assert.Equal(channel.Connection, otherChannel.Connection);
        var events = new List<string>();
        channel.OnEnd += reason =>
        {
            events.Add($"end:{reason}");
            transport.Receive(FixtureSetup.CreateOpenBatch());
            channel.Close();
        };
        channel.OnClose += reason => events.Add($"close:{reason}");
        driver.QueuedBytes = MaxBufferedBytes;
        transport.Receive(CreateUnknownRequests(channel, 0, 16_385));
        Assert.Equal(ErrorCode.Overload, channel.CloseReason);
        Assert.Null(channel.Connection);
        Assert.Equal(["end:Overload"], events);
        Assert.NotNull(otherChannel.Connection);
        Assert.Null(transport.EndReason);
        Assert.Throws<InvalidOperationException>(() => ProviderSetup.CreateChannel(transport, []));
        transport.Receive(FixtureSetup.CreateOpenBatch());
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);
        if (disconnect)
            transport.Disconnect();
        driver.QueuedBytes = 0;
        now += CapacityRetryMilliseconds;
        hub.RunReadyWork();
        Assert.Equal(["end:Overload", "close:Overload"], events);
        Assert.Equal(ErrorCode.Overload, channel.CloseReason);
        Assert.Null(transport.Endpoints.Find(Calculation.Definition.ChannelId, Role.Provider));
        if (disconnect)
        {
            Assert.Empty(driver.SentBatches);
            Assert.Equal(ErrorCode.ConnectionLoss, otherChannel.CloseReason);
        }
        else
        {
            Assert.Equal(["Close(Overload)"], driver.ReadFrames());
            otherChannel.Send(new Notice("still usable"));
            hub.RunReadyWork();
            Assert.StartsWith("Message(", Assert.Single(driver.ReadFrames()));
            var replacement = ProviderSetup.CreateChannel(transport, []);
            hub.RunReadyWork();
            transport.Receive(FixtureSetup.CreateOpenBatch());
            hub.RunReadyWork();
            Assert.NotNull(replacement.Connection);
            Assert.Equal(["Ack"], driver.ReadFrames());
        }
        now += CapacityRetryMilliseconds;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_commit_the_terminal_close_immediately_if_end_restores_capacity()
    {
        var driver = new QueuingDriver();
        var channel = Connect(driver);
        var transport = driver.Transport!;
        driver.ReadFrames();
        driver.QueuedBytes = MaxBufferedBytes;
        var events = new List<string>();
        channel.OnEnd += reason =>
        {
            events.Add($"end:{reason}");
            driver.QueuedBytes = 0;
            driver.OnSend = () =>
            {
                events.Add("send");
                transport.Receive(FixtureSetup.CreateOpenBatch());
            };
        };
        channel.OnClose += reason => events.Add($"close:{reason}");
        transport.Receive(CreateUnknownRequests(channel, 0, 16_385));
        Assert.Equal(["end:Overload", "send", "close:Overload"], events);
        Assert.Equal(["Close(Overload)"], driver.ReadFrames());
        Assert.Null(transport.Endpoints.Find(Calculation.Definition.ChannelId, Role.Provider));
        hub.RunReadyWork();
        now += CapacityRetryMilliseconds;
        Assert.False(hub.RunReadyWork());
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_close_when_even_one_rejection_exceeds_the_frame_limit()
    {
        var driver = new QueuingDriver();
        var channel = CreateChannel(driver, maxMessage: 1);
        hub.RunReadyWork();
        driver.Transport!.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        driver.Transport.Receive(CreateRequestBatch(channel, 1));
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.Overload, channel.CloseReason);
        Assert.Equal(["Close(Overload)"], driver.ReadFrames());
    }

    [Fact]
    public void should_skip_a_queued_notification_that_exceeds_the_message_limit()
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
    public void should_retire_a_pending_request_before_a_new_session_reuses_its_id(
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
        Assert.Equal(1, driver.IdentityCount);
        hub.RunReadyWork();
        Assert.Equal(2, driver.IdentityCount);
        Assert.Equal(1025, logs.Count);
        Assert.Equal(["Ack"], driver.ReadFrames());
        Assert.Equal(reuseConnectionId, connection == channel.Connection);
        transport.Receive(CreateRequestBatch(channel, 7));
        hub.RunReadyWork();
        var frames = driver.ReadFrames();
        Assert.Equal(1025, logs.Count);
        Assert.StartsWith(
            "Failure(id 7, UnhandledMessage",
            Assert.Single(frames, frame => frame.StartsWith("Failure"))
        );
    }

    [Fact]
    public void should_discard_the_queued_notifications_with_their_connection()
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
}
