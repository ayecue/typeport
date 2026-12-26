using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using Typeport.Typecast.Binary.Errors;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public class CodecReentryTests : CodecReentrySetup
{
    [Fact]
    public void should_drop_only_the_notification_that_the_codec_cannot_decode()
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        codec.OnDecode = () => throw new InvalidOperationException("bad notification");
        hub.Post(() =>
            transport.Receive(
                TestFrames.Encode(
                    Calculation.Definition.ChannelId,
                    Role.Client,
                    1,
                    (_, frames) =>
                    {
                        foreach (var text in new[] { "bad", "good" })
                            frames.WriteMessage(
                                Log.MessageType.Id,
                                null,
                                writer => LogCodec.Write(writer, new Log(text))
                            );
                    }
                )
            )
        );
        hub.RunReadyWork();
        Assert.Equal(["good"], logs);
    }

    [Fact]
    public void should_propagate_a_close_callback_error_during_notification_decode()
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        var error = new InvalidOperationException("close callback");
        channel.OnClose += _ => throw error;
        codec.OnDecode = () => channel.Close();
        hub.Post(() => transport.Receive(EncodeLog()));
        Assert.Same(error, Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork()));
        Assert.Empty(logs);
    }

    [Fact]
    public void should_settle_an_invalid_rejection_without_a_violation()
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        codec.OnDecode = () => throw ChannelException.CreateRejection(ErrorCode.Invalid);
        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                1,
                (_, frames) =>
                {
                    for (uint id = 1; id <= 2; id++)
                        frames.WriteMessage(
                            Add.MessageType.Id,
                            id,
                            writer => AddCodec.Write(writer, new Add(1, 2))
                        );
                }
            )
        );
        hub.RunReadyWork();
        Assert.Equal(
            ["Failure(id 1, HandlerFailure, )", "Failure(id 2, UnhandledMessage, )"],
            driver.ReadFrames()
        );
    }

    [Fact]
    public void should_propagate_codec_argument_errors_after_acceptance()
    {
        var error = new ArgumentException("application codec");
        var acks = 0;
        channel.OnAck += _ => acks++;
        channel.Send(outer);
        codec.OnEncode = () => throw error;
        var open = FixtureSetup.CreateOpenBatch(Calculation.Definition, 0);
        Assert.Same(error, Assert.Throws<ArgumentException>(() => transport.Receive(open)));
        Assert.Equal(1, acks);
        channel.Send(inner);
        hub.RunReadyWork();
        Assert.Equal(["Ack", Describe(inner, 0)], driver.ReadFrames());
    }

    [Fact]
    public void should_preserve_equal_sends_when_an_outer_transcode_fails()
    {
        channel.Send(outer);
        codec.OnEncode = () =>
        {
            channel.Send(inner);
            channel.Send(inner);
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        };
        transport.Receive(FixtureSetup.CreateOpenBatch(Calculation.Definition, 0));
        hub.RunReadyWork();
        Assert.Equal(["Ack", Describe(inner, 0), Describe(inner, 0)], driver.ReadFrames());
        channel.Send(FixtureSetup.CreateProgress(new("inner")));
        now = 10;
        hub.RunReadyWork();
        Assert.Equal([Describe(inner, 0)], driver.ReadFrames());
        now = 20;
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_consume_only_the_unencodable_head(bool duringDecode)
    {
        channel.Send(outer);
        var next = FixtureSetup.CreateProgress(new("next"));
        channel.Send(next);
        Action abort = () =>
        {
            channel.Send(inner);
            if (duringDecode)
                throw new DecodeException("bad body");
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        };
        if (duringDecode)
            codec.OnDecode = abort;
        else
            codec.OnEncode = abort;
        transport.Receive(FixtureSetup.CreateOpenBatch(Calculation.Definition, 0));
        hub.RunReadyWork();
        Assert.Equal(["Ack", Describe(next, 0), Describe(inner, 0)], driver.ReadFrames());
        now = 10;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_drop_the_retired_queue_after_an_aborted_transcode()
    {
        channel.Send(outer);
        codec.OnEncode = () =>
        {
            channel.Send(inner);
            driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        };
        var open = FixtureSetup.CreateOpenBatch(Calculation.Definition, 0);
        transport.Receive(open);
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        transport.Receive(EncodeClose());
        driver.QueuedBytes = 0;
        channel.Send(outer);
        codec.OnEncode = () => channel.Send(inner);
        transport.Receive(open);
        hub.RunReadyWork();
        Assert.Equal(["Ack", Describe(outer, 0), Describe(inner, 0)], driver.ReadFrames());
        now = 10;
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData(true, true)]
    [InlineData(true, false)]
    [InlineData(false, true)]
    [InlineData(false, false)]
    public void should_report_an_application_codec_error_with_the_session_active_and_tail_runnable(
        bool retry,
        bool duringDecode
    )
    {
        var second = FixtureSetup.CreateProgress(new("second"));
        var open = FixtureSetup.CreateOpenBatch(Calculation.Definition, 0);
        var acks = 0;
        channel.OnAck += _ => acks++;
        channel.Send(outer);
        channel.Send(second);
        var failure = new InvalidOperationException("application codec");
        Action abort = () =>
        {
            channel.Send(inner);
            throw failure;
        };
        if (duringDecode)
            codec.OnDecode = abort;
        else
            codec.OnEncode = abort;
        if (retry)
        {
            driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            transport.Receive(open);
            driver.QueuedBytes = 0;
            now = 10;
            Assert.Same(
                failure,
                Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork())
            );
        }
        else
            Assert.Same(
                failure,
                Assert.Throws<InvalidOperationException>(() => transport.Receive(open))
            );
        Assert.Equal(1, acks);
        Assert.Equal(1u, channel.Connection);
        Assert.Null(transport.EndReason);
        now += 10;
        hub.RunReadyWork();
        Assert.Equal(["Ack", Describe(second, 0), Describe(inner, 0)], driver.ReadFrames());
        now += 10;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_never_retry_a_failed_transcode_that_generates_different_bodies()
    {
        var peerDriver = new QueuingDriver();
        var peer = new Transport(hub, peerDriver);
        var provider = new CalculatorChannel(
            peer,
            new FixtureSetup.Logger([]),
            new ChannelOptions
            {
                WithoutHealthCheck = true,
                Codec = codec,
                MaxQueue = 2,
            }
        );
        hub.RunReadyWork();
        peerDriver.ReadFrames();
        provider.Send(outer);
        var calls = 0;
        Action? encode = null;
        encode = () =>
        {
            provider.Send(FixtureSetup.CreateProgress(new($"attempt {++calls}")));
            codec.OnEncode = encode;
            provider.Send(outer);
        };
        codec.OnEncode = encode;
        peer.Receive(FixtureSetup.CreateOpenBatch(Calculation.Definition, 0));
        hub.RunReadyWork();
        Assert.Equal(
            ["Ack", Describe(FixtureSetup.CreateProgress(new("attempt 1")), 0)],
            peerDriver.ReadFrames()
        );
        now = 10;
        Assert.False(hub.RunReadyWork());
        Assert.Equal(1, calls);
        codec.OnEncode = null;
        provider.Send(inner);
        hub.RunReadyWork();
        Assert.Equal([Describe(inner, 0)], peerDriver.ReadFrames());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_preserve_both_frames_on_encoder_reentry(bool sibling)
    {
        var tracker = new TrackerChannel(
            transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        hub.RunReadyWork();
        driver.ReadFrames();
        var value = new Notice("inner");
        codec.OnEncode = () =>
        {
            if (sibling)
                tracker.SendPrompt(value);
            else
                channel.SendPrompt(inner);
        };
        channel.Send(outer);
        transport.Writer.FlushAll();
        var innerFrameText = sibling
            ? $"Message(type {Notice.MessageType.Id}, id none, body {FixtureSetup.EncodeToHex(w => NoticeCodec.Write(w, value))})"
            : Describe(inner);
        Assert.Equal([innerFrameText, Describe(outer)], driver.ReadFrames());
        Assert.True(transport.Writer.IsIdle());
        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_commit_the_outer_frame_only_on_handled_refusal(bool handle)
    {
        channel.Send(outer);
        codec.OnEncode = () =>
        {
            channel.Send(inner);
            driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            if (handle)
                Assert.Equal(
                    ErrorCode.Overload,
                    Assert.Throws<ChannelException>(() => channel.Send(inner)).Code
                );
            else
                channel.Send(inner);
        };
        transport.Receive(FixtureSetup.CreateOpenBatch(Calculation.Definition, 0));
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        codec.OnEncode = () => Assert.Fail("Retried the original codec");
        driver.QueuedBytes = 0;
        now = 10;
        hub.RunReadyWork();
        if (handle)
            Assert.Equal([Describe(outer, 0), Describe(inner, 0)], driver.ReadFrames());
        else
            Assert.Equal([Describe(inner, 0)], driver.ReadFrames());
        now = 20;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_not_repeat_codec_side_effects_when_capacity_changes_during_transcoding()
    {
        channel.Send(outer);
        codec.OnEncode = () =>
        {
            channel.Send(inner);
            driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        };
        transport.Receive(FixtureSetup.CreateOpenBatch(Calculation.Definition, 0));
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        codec.OnEncode = () => Assert.Fail("Retry re-encoded a notification");
        driver.QueuedBytes = 0;
        now = 10;
        hub.RunReadyWork();
        Assert.Equal([Describe(outer, 0), Describe(inner, 0)], driver.ReadFrames());
    }

    [Fact]
    public void should_preserve_fifo_when_transcoding_sends_a_notification()
    {
        var other = FixtureSetup.CreateProgress(new("other"));
        channel.Send(outer);
        channel.Send(other);
        codec.OnEncode = () => channel.Send(inner);
        transport.Receive(FixtureSetup.CreateOpenBatch(Calculation.Definition, 0));
        hub.RunReadyWork();
        Assert.Equal(
            ["Ack", Describe(outer, 0), Describe(other, 0), Describe(inner, 0)],
            driver.ReadFrames()
        );
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_refuse_a_nested_send_when_the_queue_or_driver_is_full(bool fullDriver)
    {
        var peerDriver = new QueuingDriver();
        var peer = new Transport(hub, peerDriver);
        var provider = new CalculatorChannel(
            peer,
            new FixtureSetup.Logger([]),
            new ChannelOptions
            {
                WithoutHealthCheck = true,
                Codec = codec,
                MaxQueue = fullDriver ? 2 : 1,
            }
        );
        hub.RunReadyWork();
        peerDriver.ReadFrames();
        provider.Send(outer);
        ChannelException? refusal = null;
        codec.OnEncode = () =>
        {
            if (fullDriver)
                peerDriver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            refusal = Assert.Throws<ChannelException>(() => provider.Send(inner));
            peerDriver.QueuedBytes = 0;
        };
        peer.Receive(FixtureSetup.CreateOpenBatch(Calculation.Definition, 0));
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.Overload, refusal?.Code);
        Assert.Equal(["Ack", Describe(outer, 0)], peerDriver.ReadFrames());
    }

    [Fact]
    public void should_preserve_a_nested_send_when_the_outer_encoder_throws()
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        codec.OnEncode = () =>
        {
            channel.Send(inner);
            throw new InvalidOperationException();
        };
        Assert.Throws<InvalidOperationException>(() => channel.Send(outer));
        hub.RunReadyWork();
        Assert.Equal([Describe(inner)], driver.ReadFrames());
    }

    [Fact]
    public void should_check_capacity_again_after_a_nested_write()
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes - 1;
        codec.OnEncode = () => channel.Send(inner);
        Assert.Equal(
            ErrorCode.Overload,
            Assert.Throws<ChannelException>(() => channel.Send(outer)).Code
        );
        driver.QueuedBytes = 0;
        hub.RunReadyWork();
        Assert.Equal([Describe(inner)], driver.ReadFrames());
    }

    [Theory]
    [InlineData("encode")]
    [InlineData("capacity")]
    [InlineData("disconnect")]
    [InlineData("close")]
    public void should_never_commit_a_direct_send_for_a_retired_session(string operation)
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        if (operation == "disconnect")
            codec.OnEncode = transport.Disconnect;
        else if (operation == "close")
            codec.OnEncode = () => channel.Close();
        else
        {
            Action replace = () =>
            {
                transport.Receive(EncodeClose());
                transport.Receive(FixtureSetup.CreateOpenBatch());
                channel.Send(inner);
            };
            if (operation == "capacity")
                driver.OnCapacity = replace;
            else
                codec.OnEncode = replace;
        }
        var error = Assert.Throws<ChannelException>(() => channel.SendPrompt(outer));
        Assert.Equal(ChannelExceptionKind.ChannelEnd, error.Kind);
        hub.RunReadyWork();
        var frames = driver.ReadFrames();
        switch (operation)
        {
            case "disconnect":
                Assert.Empty(frames);
                Assert.Equal(ErrorCode.ConnectionLoss, error.Code);
                break;
            case "close":
                Assert.Equal(["Close(ClosedChannel)"], frames);
                break;
            default:
                Assert.Equal(1u, channel.Connection);
                Assert.Equal(["Ack", Describe(inner)], frames);
                break;
        }
        Assert.True(transport.Writer.IsIdle());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_preserve_the_new_queue_on_transcode_abort(bool duringDecode)
    {
        channel.Send(outer);
        var acks = 0;
        channel.OnAck += _ => acks++;
        channel.OnEnd += _ => channel.Send(inner);
        Action retire = () => transport.Receive(EncodeClose());
        if (duringDecode)
            codec.OnDecode = retire;
        else
            codec.OnEncode = retire;
        transport.Receive(FixtureSetup.CreateOpenBatch(Calculation.Definition, 0));
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        Assert.Null(channel.Connection);
        Assert.Equal(0, acks);
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(["Ack", Describe(inner)], driver.ReadFrames());
        Assert.Equal(1, acks);
    }

    [Fact]
    public void should_not_queue_a_preconnection_write_after_negotiation_has_finished()
    {
        codec.OnEncode = () => transport.Receive(FixtureSetup.CreateOpenBatch());
        Assert.Equal(
            ChannelExceptionKind.ChannelEnd,
            Assert.Throws<ChannelException>(() => channel.Send(outer)).Kind
        );
        channel.Send(inner);
        hub.RunReadyWork();
        Assert.Equal(["Ack", Describe(inner)], driver.ReadFrames());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_discard_the_old_decode_result_after_connection_id_reuse(bool request)
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        codec.OnDecode = () =>
        {
            transport.Receive(EncodeClose());
            transport.Receive(FixtureSetup.CreateOpenBatch());
        };
        var input = TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            1,
            (_, frames) =>
            {
                if (request)
                    frames.WriteMessage(
                        Add.MessageType.Id,
                        11,
                        writer => AddCodec.Write(writer, new Add(1, 2))
                    );
                else
                    frames.WriteMessage(
                        Log.MessageType.Id,
                        null,
                        writer => LogCodec.Write(writer, new Log("hello"))
                    );
            }
        );
        transport.Receive(input);
        hub.RunReadyWork();
        Assert.Empty(logs);
        Assert.Equal(["Ack"], driver.ReadFrames());
        transport.Receive(input);
        hub.RunReadyWork();
        if (request)
            Assert.StartsWith("Failure(id 11,", Assert.Single(driver.ReadFrames()));
        else
            Assert.Equal(["hello"], logs);
    }
}
