using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public class AcceptanceTests : AcceptanceSetup
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_release_a_failed_attempt_before_propagating_an_unexpected_error(bool retry)
    {
        var open = FixtureSetup.CreateOpenBatch();
        if (retry)
        {
            driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            transport.Receive(open);
            driver.QueuedBytes = 0;
        }
        driver.OnRandom = () => throw new ApplicationException();
        if (retry)
        {
            now = 10;
            Assert.Throws<ApplicationException>(() => hub.RunReadyWork());
        }
        else
            Assert.Throws<ApplicationException>(() => transport.Receive(open));
        Assert.Null(channel.Connection);
        Assert.Null(channel.CloseReason);
        transport.Receive(open);
        hub.RunReadyWork();
        Assert.Equal(["ack"], events);
        Assert.Equal(["Ack"], driver.ReadFrames());
    }

    [Fact]
    public void should_not_cancel_replacement_work_after_the_old_ack_flush_throws()
    {
        PrepareAckFlush();
        var value = FixtureSetup.CreateProgress(new("replacement"));
        driver.OnSend = () =>
        {
            transport.Receive(EncodeClose());
            driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            channel.Send(value);
            transport.Receive(FixtureSetup.CreateOpenBatch());
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        };
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(["end:Denial"], events);
        Assert.Null(channel.Connection);
        driver.ReadFrames();
        driver.QueuedBytes = 0;
        now = 10;
        hub.RunReadyWork();
        Assert.Equal(["end:Denial", "ack"], events);
        Assert.Equal(["Ack", Describe(value)], driver.ReadFrames());
    }

    [Theory]
    [InlineData("entropy", false)]
    [InlineData("capacity", false)]
    [InlineData("ack", false)]
    [InlineData("entropy", true)]
    [InlineData("capacity", true)]
    [InlineData("ack", true)]
    public void should_allow_a_repeat_after_precommit_failure(string stage, bool retry)
    {
        var open = FixtureSetup.CreateOpenBatch();
        if (retry)
        {
            driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            transport.Receive(open);
            driver.QueuedBytes = 0;
        }
        Action fail = () =>
        {
            if (retry)
                throw new TimeoutException();
            throw new ArgumentException();
        };
        if (stage == "entropy")
            driver.OnRandom = fail;
        else if (stage == "capacity")
            driver.OnCapacity = fail;
        else
            driver.OnRandom = () => driver.OnCapacity = fail;
        if (retry)
        {
            now = 10;
            hub.RunReadyWork();
        }
        else
            transport.Receive(open);

        Assert.Null(channel.Connection);
        Assert.Null(channel.CloseReason);
        Assert.Empty(events);
        now += 10;
        Assert.False(hub.RunReadyWork());
        transport.Receive(open);
        hub.RunReadyWork();
        Assert.Equal(["ack"], events);
        Assert.Equal(["Ack"], driver.ReadFrames());
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public void should_finish_acceptance_after_a_synchronous_ack_flush_throws(
        bool retry,
        bool retire
    )
    {
        PrepareAckFlush();
        var value = FixtureSetup.CreateProgress(new("queued"));
        channel.Send(value);
        var open = FixtureSetup.CreateOpenBatch();
        if (retry)
        {
            driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            transport.Receive(open);
            driver.QueuedBytes = 0;
        }
        driver.OnSend = () =>
        {
            Assert.Equal(1u, channel.Connection);
            if (retire)
                transport.Receive(EncodeClose());
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        };
        if (retry)
            now = 10;
        else
            transport.Receive(open);
        hub.RunReadyWork();
        var frames = driver.ReadFrames();
        Assert.Single(frames, frame => frame == "Ack");
        if (retire)
        {
            Assert.Equal(["end:Denial"], events);
            Assert.Null(channel.Connection);
            Assert.DoesNotContain(Describe(value), frames);
            return;
        }
        Assert.Equal(["ack"], events);
        Assert.Single(frames, frame => frame == Describe(value));
        transport.Receive(open);
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        Assert.Equal(["ack"], events);
    }

    [Fact]
    public void should_end_before_accepting_an_open_during_a_timeout_write()
    {
        var peerDriver = new QueuingDriver();
        var peer = new Transport(hub, peerDriver);
        var provider = new CalculatorChannel(
            peer,
            new FixtureSetup.Logger([]),
            new ChannelOptions { HealthCheck = new HealthCheck(100, 0, 0) }
        );
        hub.RunReadyWork();
        peer.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        peerDriver.ReadFrames();
        provider.OnAck += _ => events.Add("ack");
        provider.OnEnd += reason => events.Add($"end:{reason}");
        peerDriver.OnCapacity = () => peer.Receive(FixtureSetup.CreateOpenBatch());
        provider.RunHealthCheck();
        hub.RunReadyWork();
        Assert.Equal(["end:Timeout", "ack"], events);
        Assert.Equal(["Close(Timeout)", "Ack"], peerDriver.ReadFrames());
        Assert.Equal(1u, provider.Connection);
    }

    [Theory]
    [InlineData("entropy", true)]
    [InlineData("entropy", false)]
    [InlineData("capacity", true)]
    [InlineData("capacity", false)]
    [InlineData("ack", true)]
    [InlineData("ack", false)]
    public void should_accept_a_new_open_after_driver_failure_on_retry(string stage, bool overload)
    {
        var value = FixtureSetup.CreateProgress(new("queued"));
        channel.Send(value);
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        transport.Receive(FixtureSetup.CreateOpenBatch());
        driver.QueuedBytes = 0;
        Action fail = () =>
        {
            if (overload)
                throw ChannelException.CreateRejection(ErrorCode.Overload);
            throw new InvalidOperationException();
        };
        if (stage == "entropy")
            driver.OnRandom = fail;
        else if (stage == "capacity")
            driver.OnCapacity = fail;
        else
            driver.OnRandom = () => driver.OnCapacity = fail;
        now = 10;
        Assert.True(hub.RunReadyWork());
        Assert.Null(channel.Connection);
        Assert.Null(channel.CloseReason);
        Assert.Empty(events);
        now = 20;
        Assert.False(hub.RunReadyWork());
        Assert.Empty(driver.SentBatches);
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(["ack"], events);
        Assert.Equal(["Ack", Describe(value)], driver.ReadFrames());
    }

    [Fact]
    public void should_delay_activation_until_ack_commit()
    {
        var first = FixtureSetup.CreateProgress(new("first"));
        var next = FixtureSetup.CreateProgress(new("next"));
        channel.Send(first);
        driver.OnRandom = () => driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        transport.Receive(FixtureSetup.CreateOpenBatch());
        channel.Send(next);
        driver.RandomBytes[0] = 3;
        now = 10;
        hub.RunReadyWork();
        Assert.Null(channel.Connection);
        Assert.Null(channel.Version);
        Assert.Empty(events);
        Assert.Empty(driver.SentBatches);
        driver.QueuedBytes = 0;
        now = 20;
        hub.RunReadyWork();
        Assert.Equal(1u, channel.Connection);
        Assert.Equal(1, driver.IdentityCount);
        Assert.Equal(["ack"], events);
        Assert.Equal(["Ack", Describe(first), Describe(next)], driver.ReadFrames());
        now = 30;
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_ignore_acceptance_after_disconnect(bool duringEntropy)
    {
        driver.OnRandom = () =>
        {
            if (duringEntropy)
                transport.Disconnect();
            else
                driver.OnCapacity = transport.Disconnect;
        };
        transport.Receive(FixtureSetup.CreateOpenBatch());
        now = 20;
        Assert.False(hub.RunReadyWork());
        Assert.Null(channel.Connection);
        Assert.Equal(ErrorCode.ConnectionLoss, channel.CloseReason);
        Assert.Equal(["close:ConnectionLoss"], events);
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_ignore_a_repeat_during_the_refusal_capacity_check()
    {
        var open = FragmentSetup.CreateOpen(Calculation.Definition);
        open.Id = 7;
        open.Fingerprint ^= 1;
        driver.OnCapacity = () => transport.Receive(FixtureSetup.CreateOpenBatch());
        transport.Receive(EncodeControl(open));
        hub.RunReadyWork();
        Assert.Null(channel.Connection);
        Assert.StartsWith(
            "Refuse(id 7, reason VersionMismatch,",
            Assert.Single(driver.ReadFrames())
        );

        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
    }

    [Fact]
    public void should_ignore_an_incompatible_repeat_during_acceptance()
    {
        var repeat = FragmentSetup.CreateOpen(Calculation.Definition);
        repeat.Id = 7;
        repeat.Fingerprint ^= 1;
        driver.OnRandom = () => transport.Receive(EncodeControl(repeat));
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        Assert.Equal(["ack"], events);
        Assert.Equal(1, driver.IdentityCount);
    }

    [Theory]
    [InlineData(7, true)]
    [InlineData(7, false)]
    [InlineData(8, true)]
    [InlineData(8, false)]
    public void should_own_one_attempt_during_entropy(uint id, bool block)
    {
        var other = FragmentSetup.CreateOpen(Calculation.Definition);
        other.Id = id;
        driver.OnRandom = () =>
        {
            transport.Receive(EncodeControl(other));
            if (block)
                driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        };
        transport.Receive(FixtureSetup.CreateOpenBatch());
        if (block)
        {
            transport.Receive(EncodeControl(other));
            Assert.Empty(events);
            Assert.Null(channel.Connection);
            driver.QueuedBytes = 0;
            now = 10;
        }
        hub.RunReadyWork();
        var reply = Assert.Single(driver.SentBatches);
        Assert.StartsWith("Ack(id 7,", Assert.Single(TestFrames.Decode(reply).Frames));
        driver.SentBatches.Clear();
        transport.Receive(EncodeControl(other));
        hub.RunReadyWork();
        var result = Assert.Single(driver.SentBatches);
        if (id == 7)
            Assert.Equal(reply, result);
        else
            Assert.StartsWith(
                "Refuse(id 8, reason Busy,",
                Assert.Single(TestFrames.Decode(result).Frames)
            );
        Assert.Equal(["ack"], events);
        Assert.Equal(1, driver.IdentityCount);
    }

    [Fact]
    public void should_install_after_commit_before_the_ack_flush_calls_the_driver()
    {
        PrepareAckFlush();
        driver.OnSend = () =>
        {
            Assert.Equal(1u, channel.Connection);
            transport.Receive(EncodeClose());
        };
        transport.Receive(FixtureSetup.CreateOpenBatch());
        Assert.Equal(["end:Denial"], events);
        Assert.Null(channel.Connection);
        hub.RunReadyWork();
        Assert.Single(driver.ReadFrames(), frame => frame == "Ack");
    }

    [Theory]
    [InlineData("close")]
    [InlineData("disconnect")]
    [InlineData("reopen")]
    [InlineData("defer")]
    public void should_suppress_an_obsolete_listen_after_nested_end(string operation)
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        channel.OnEnd += _ =>
        {
            switch (operation)
            {
                case "close":
                    channel.Close();
                    break;
                case "disconnect":
                    transport.Disconnect();
                    break;
                default:
                    if (operation == "defer")
                        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
                    transport.Receive(FixtureSetup.CreateOpenBatch());
                    driver.QueuedBytes = 0;
                    break;
            }
        };
        transport.Receive(EncodeClose());
        now = 10;
        hub.RunReadyWork();
        if (operation is "close" or "disconnect")
        {
            Assert.Empty(driver.SentBatches);
            Assert.Equal(["ack", "end:Denial", $"close:{channel.CloseReason}"], events);
            Assert.Null(channel.Connection);
        }
        else
        {
            Assert.StartsWith(
                "Ack(",
                Assert.Single(TestFrames.Decode(Assert.Single(driver.SentBatches)).Frames)
            );
            Assert.Equal(["ack", "end:Denial", "ack"], events);
            Assert.Equal(1u, channel.Connection);
        }
    }

    [Fact]
    public void should_cancel_a_candidate_if_closed_while_waiting()
    {
        driver.OnRandom = () => driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        transport.Receive(FixtureSetup.CreateOpenBatch());
        channel.Close();
        driver.QueuedBytes = 0;
        now = 20;
        Assert.False(hub.RunReadyWork());
        Assert.Equal(["close:ClosedChannel"], events);
        Assert.Null(channel.Connection);
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_not_publish_a_health_timer_cancelled_during_registration()
    {
        Action? onClock = null;
        var clock = new Hub(() =>
        {
            var callback = onClock;
            onClock = null;
            callback?.Invoke();
            return now;
        });
        var peerDriver = new QueuingDriver();
        var peer = new Transport(clock, peerDriver);
        var provider = new CalculatorChannel(
            peer,
            new FixtureSetup.Logger([]),
            new ChannelOptions { HealthCheck = new HealthCheck(10, 0, 1) }
        );
        onClock = () => provider.Close();
        clock.RunReadyWork();
        now = 20;
        Assert.False(clock.RunReadyWork());
        Assert.Empty(peerDriver.SentBatches);
    }
}
