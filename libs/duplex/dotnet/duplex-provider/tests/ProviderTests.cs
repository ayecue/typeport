using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public class ProviderTests : CalculatorSetup
{
    [Fact]
    public void should_detach_before_posted_start_and_preserve_the_first_close_reason()
    {
        var closeReasons = new List<ErrorCode>();
        channel.OnClose += closeReasons.Add;
        channel.Close(ErrorCode.Timeout);
        var replacement = CreateChannel(transport, logs);
        channel.Close();
        hub.RunReadyWork();
        Assert.Equal([ErrorCode.Timeout], closeReasons);
        Assert.Equal(ErrorCode.Timeout, channel.CloseReason);
        Assert.Equal(["Listen"], TestFrames.Decode(Assert.Single(driver.SentBatches)).Frames);
        transport.Receive(FixtureSetup.CreateOpenBatch());
        Assert.NotNull(replacement.Connection);
        Assert.Null(channel.Connection);
    }

    [Fact]
    public void should_replay_only_the_first_ack()
    {
        var connections = new List<ActiveConnection>();
        channel.OnAck += connections.Add;
        hub.RunReadyWork();
        driver.SentBatches.Clear();
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        var first = FixtureSetup.CreateOpenBatch();
        var other = FragmentSetup.CreateOpen(Calculation.Definition);
        other.Id = 8;
        transport.Receive(first);
        transport.Receive(EncodeControl(other));
        Assert.Equal(0, driver.IdentityCount);
        driver.QueuedBytes = 0;
        now = 10;
        hub.RunReadyWork();
        var reply = Assert.Single(driver.SentBatches);
        Assert.StartsWith("Ack(id 7,", Assert.Single(TestFrames.Decode(reply).Frames));
        driver.SentBatches.Clear();
        transport.Receive(first);
        hub.RunReadyWork();
        Assert.Equal(reply, Assert.Single(driver.SentBatches));
        driver.SentBatches.Clear();
        transport.Receive(EncodeControl(other));
        hub.RunReadyWork();
        Assert.StartsWith(
            "Refuse(id 8, reason Busy,",
            Assert.Single(TestFrames.Decode(Assert.Single(driver.SentBatches)).Frames)
        );
        Assert.Single(connections);
        Assert.Equal(1, driver.IdentityCount);
    }

    [Fact]
    public void should_submit_queued_output_before_ack_subscribers()
    {
        hub.RunReadyWork();
        driver.SentBatches.Clear();
        var first = FixtureSetup.CreateProgress(new("before"));
        var next = FixtureSetup.CreateProgress(new("during"));
        channel.Send(first);
        channel.OnAck += _ => channel.Send(next);
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        var reader = new TestFrames.Reader();
        var frames = driver
            .SentBatches.SelectMany(reader.Read)
            .SelectMany(slice => slice.Frames)
            .ToList();
        Assert.Equal(3, frames.Count);
        Assert.StartsWith("Ack(", frames[0]);
        Assert.Contains(
            FixtureSetup.EncodeToHex(writer => ProgressCodec.Write(writer, first)),
            frames[1]
        );
        Assert.Contains(
            FixtureSetup.EncodeToHex(writer => ProgressCodec.Write(writer, next)),
            frames[2]
        );
    }

    [Fact]
    public void should_relisten_after_a_peer_close_and_cancel_the_old_retry()
    {
        hub.RunReadyWork();
        var listen = Assert.Single(driver.SentBatches);
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.SentBatches.Clear();
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                channel.Connection!.Value,
                (_, frames) => frames.WriteEncodedMessage(999, 1, [])
            )
        );
        driver.QueuedBytes = 0;
        channel.OnEnd += _ => channel.Send(FixtureSetup.CreateProgress(default));
        transport.Receive(
            EncodeControl(
                new Control(FrameKind.Close) { Reason = ErrorCode.Timeout },
                channel.Connection.Value
            )
        );
        hub.RunReadyWork();
        Assert.Equal(listen, Assert.Single(driver.SentBatches));
        driver.SentBatches.Clear();
        now += 10;
        Assert.False(hub.RunReadyWork());
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        var reader = new TestFrames.Reader();
        var frames = driver.SentBatches.SelectMany(reader.Read).SelectMany(slice => slice.Frames);
        Assert.Collection(
            frames,
            ack => Assert.StartsWith("Ack(", ack),
            message => Assert.StartsWith("Message(", message)
        );
    }

    [Fact]
    public void should_exclude_overloaded_sends_from_later_flushes()
    {
        channel.Close();
        var limitedChannel = new CalculatorChannel(
            transport,
            new FixtureSetup.Logger([]),
            new ChannelOptions { MaxQueue = 1, WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        driver.SentBatches.Clear();
        var message = FixtureSetup.CreateProgress(default);
        limitedChannel.Send(message);
        Assert.Equal(
            ErrorCode.Overload,
            Assert.Throws<ChannelException>(() => limitedChannel.Send(message)).Code
        );
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(2, driver.ReadFrames().Count);
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        Assert.Equal(
            ErrorCode.Overload,
            Assert.Throws<ChannelException>(() => limitedChannel.SendPrompt(message)).Code
        );
        driver.QueuedBytes = 0;
        now += 20;
        Assert.False(hub.RunReadyWork());
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_reject_a_malformed_request_and_discard_a_malformed_notification()
    {
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                channel.Connection!.Value,
                (_, frames) =>
                {
                    frames.WriteEncodedMessage(Log.MessageType.Id, null, []);
                    frames.WriteEncodedMessage(Add.MessageType.Id, 11, []);
                    frames.WriteMessage(
                        Log.MessageType.Id,
                        null,
                        writer => LogCodec.Write(writer, new Log("valid"))
                    );
                }
            )
        );
        hub.RunReadyWork();
        Assert.Equal(["valid"], logs);
        Assert.Equal(["Failure(id 11, MalformedMessage, )"], driver.ReadFrames());
    }

    [Fact]
    public void should_deliver_notifications_and_cancel_unstarted_requests_before_peer_close()
    {
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        channel.OnEnd += reason => logs.Add($"end:{reason}");
        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                channel.Connection!.Value,
                (_, frames) =>
                {
                    frames.WriteMessage(
                        Log.MessageType.Id,
                        null,
                        writer => LogCodec.Write(writer, new Log("before close"))
                    );
                    frames.WriteMessage(
                        Add.MessageType.Id,
                        11,
                        writer => AddCodec.Write(writer, new Add(1, 2))
                    );
                    frames.WriteControl(
                        new Control(FrameKind.Close) { Reason = ErrorCode.ClosedChannel }
                    );
                }
            )
        );
        hub.RunReadyWork();
        Assert.Equal(["before close", "end:ClosedChannel"], logs);
        Assert.Null(channel.Connection);
        Assert.Empty(driver.ReadFrames());
    }

    [Fact]
    public void should_reject_descriptors_from_the_wrong_direction_or_protocol()
    {
        ProviderChannel provider = channel;
        Assert.Throws<ArgumentException>(() => provider.Send(new Log("inbound")));
        Assert.Throws<ArgumentException>(() => provider.SendPrompt(new Add(1, 2)));
        Assert.Throws<ArgumentException>(() => provider.Send(new Notice("other")));
        Assert.Throws<ArgumentException>(() => provider.SubmitDelivery(new Position(1, "other")));
    }
}
