using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public class DriverFailureTests : TransportSetup
{
    [Theory]
    [InlineData(false, typeof(InvalidOperationException))]
    [InlineData(false, typeof(TimeoutException))]
    [InlineData(false, typeof(IOException))]
    [InlineData(false, typeof(System.Net.Sockets.SocketException))]
    [InlineData(true, typeof(InvalidOperationException))]
    public void should_propagate_a_handler_error_during_driver_submission(bool peer, Type type)
    {
        var target = peer ? new Transport(hub, new QueuingDriver()) : transport;
        var failure = (Exception)Activator.CreateInstance(type)!;
        var router = new CallbackRouter { OnLog = () => throw failure };
        var receiver = new CalculatorChannel(
            target,
            router,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        var source = peer ? CreateChannel(transport, []) : receiver;
        hub.RunReadyWork();
        if (peer)
            target.Receive(FixtureSetup.CreateOpenBatch());
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        driver.OnSend = () => target.Receive(EncodeLog());
        var value = FixtureSetup.CreateProgress(new("output"));
        source.Send(value);
        Assert.Same(failure, Record.Exception(() => hub.RunReadyWork()));
        Assert.Null(transport.EndReason);
        Assert.Null(target.EndReason);
        Assert.Equal([Describe(value)], driver.ReadFrames());
        source.Send(value);
        hub.RunReadyWork();
        Assert.Equal([Describe(value)], driver.ReadFrames());
    }

    [Fact]
    public void should_propagate_an_end_callback_error_during_driver_submission()
    {
        var channel = CreateChannel(transport, []);
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        var failure = new InvalidOperationException();
        channel.OnEnd += _ => throw failure;
        driver.OnSend = () => channel.Close();
        channel.Send(FixtureSetup.CreateProgress(new("output")));
        Assert.Same(failure, Record.Exception(() => hub.RunReadyWork()));
        Assert.Equal(ErrorCode.ClosedChannel, channel.CloseReason);
        Assert.Null(transport.EndReason);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_propagate_an_ack_callback_error_during_another_acceptance(bool entropy)
    {
        var channel = CreateChannel(transport, []);
        var peer = new Transport(hub, new QueuingDriver());
        var other = CreateChannel(peer, []);
        hub.RunReadyWork();
        var failure = new TimeoutException();
        other.OnAck += _ => throw failure;
        var open = FixtureSetup.CreateOpenBatch();
        Action receive = () => peer.Receive(open);
        if (entropy)
            driver.OnRandom = receive;
        else
            driver.OnCapacity = receive;
        Assert.Same(failure, Record.Exception(() => transport.Receive(open)));
        Assert.Null(channel.Connection);
        Assert.Equal(1u, other.Connection);
        transport.Receive(open);
        Assert.Equal(1u, channel.Connection);
    }

    [Fact]
    public void should_disconnect_if_the_driver_fails_after_a_successful_callback()
    {
        var channel = CreateChannel(transport, []);
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.OnSend = () =>
        {
            transport.Receive(EncodeLog());
            throw new IOException();
        };
        channel.Send(FixtureSetup.CreateProgress(new("output")));
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, transport.EndReason);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_finish_disconnect_before_surfacing_a_cleanup_callback_error(bool release)
    {
        var channel = CreateChannel(transport, []);
        var otherChannel = new TrackerChannel(
            transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        hub.RunReadyWork();
        driver.ReadFrames();
        var failure = new InvalidOperationException("application");
        if (release)
        {
            var strategy = transport.RegisterStrategy(new CallbackStrategy());
            otherChannel.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
            strategy.OnRelease = () => throw failure;
        }
        else
            channel.OnEnd += _ => throw failure;
        driver.OnSend = () => throw new TimeoutException();
        channel.Send(FixtureSetup.CreateProgress(new("output")));
        Assert.Same(failure, Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork()));
        Assert.Equal(ErrorCode.ConnectionLoss, channel.CloseReason);
        Assert.Equal(ErrorCode.ConnectionLoss, otherChannel.CloseReason);
        Assert.Null(transport.Endpoints.Find(Calculation.Definition.ChannelId, Role.Provider));
        Assert.Null(transport.Endpoints.Find(Tracking.Definition.ChannelId, Role.Provider));
        // The strategy can already have requested another turn before submission failed.
        hub.RunReadyWork();
        Assert.Single(driver.SentBatches);
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData(true, false, false)]
    [InlineData(true, false, true)]
    [InlineData(true, true, false)]
    [InlineData(true, true, true)]
    [InlineData(false, false, false)]
    [InlineData(false, false, true)]
    [InlineData(false, true, false)]
    [InlineData(false, true, true)]
    public void should_disconnect_all_channels_after_a_failed_ack_submission(
        bool synchronous,
        bool retry,
        bool secure
    )
    {
        var records = secure ? new RecordSecurity() : null;
        var peerDriver = new QueuingDriver();
        var peer = new Transport(hub, peerDriver, records);
        var channel = CreateChannel(peer, []);
        var otherChannel = new TrackerChannel(
            peer,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        peer.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        hub.RunReadyWork();
        peerDriver.SentBatches.Clear();
        var seals = records?.SealCount;
        var events = new List<string>();
        channel.OnAck += _ => events.Add("ack");
        channel.OnEnd += reason => events.Add($"end:{reason}");
        channel.OnClose += reason => events.Add($"close:{reason}");
        var value = FixtureSetup.CreateProgress(new("queued"));
        channel.Send(value);
        var open = FixtureSetup.CreateOpenBatch();
        // Fill the batch before the pending Ack has priority over direct sends.
        if (synchronous)
            otherChannel.Send(new Notice(new string('x', 65_520)));
        if (retry)
        {
            peerDriver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            peer.Receive(open);
            peerDriver.QueuedBytes = 0;
        }
        peerDriver.OnSend = () =>
        {
            Assert.Equal(1u, channel.Connection);
            if (retry)
                throw new TimeoutException();
            throw new InvalidOperationException();
        };
        if (retry)
            now = 10;
        else
            peer.Receive(open);
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, peer.EndReason);
        Assert.Equal(ErrorCode.ConnectionLoss, otherChannel.CloseReason);
        Assert.Null(channel.Connection);
        Assert.Null(otherChannel.Connection);
        Assert.Null(peer.Endpoints.Find(Calculation.Definition.ChannelId, Role.Provider));
        Assert.Null(peer.Endpoints.Find(Tracking.Definition.ChannelId, Role.Provider));
        Assert.Equal(
            ErrorCode.ConnectionLoss,
            Assert.Throws<ChannelException>(() => channel.Send(value)).Code
        );
        if (synchronous)
            Assert.Equal(["end:ConnectionLoss", "close:ConnectionLoss"], events);
        else
            Assert.Equal(["ack", "end:ConnectionLoss", "close:ConnectionLoss"], events);
        var record = Assert.Single(peerDriver.SentBatches);
        if (records != null)
        {
            Assert.Equal(0xAA, record[0]);
            Assert.Equal(seals + 1, records.SealCount);
        }
        peer.Receive(open);
        now += 10;
        Assert.False(hub.RunReadyWork());
        Assert.True(peer.Writer.IsIdle());
        Assert.Single(peerDriver.SentBatches);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_end_without_submitting_application_records_when_handshake_submission_fails(
        bool initiate
    )
    {
        var records = new RecordSecurity(initiate) { IsReady = false };
        var peerDriver = new QueuingDriver();
        using var owner = Transport.Prepare(hub, peerDriver, security: records);
        var peer = owner.Transport;
        var channel = CreateChannel(peer, []);
        peerDriver.OnSend = () => throw new IOException("lost connection");
        owner.Start();
        hub.RunReadyWork();
        if (!initiate)
            peer.Receive([1]);
        Assert.Equal(ErrorCode.ConnectionLoss, peer.EndReason);
        Assert.Equal(ErrorCode.ConnectionLoss, channel.CloseReason);
        Assert.Equal(0, records.SealCount);
        Assert.Single(peerDriver.SentBatches);
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_clear_output_and_preserve_the_hub_on_write_failure(bool prompt)
    {
        var first = CreateChannel(transport, []);
        var secondDriver = new QueuingDriver();
        var other = new Transport(hub, secondDriver);
        var second = CreateChannel(other, []);
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        other.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        secondDriver.ReadFrames();
        var value = FixtureSetup.CreateProgress(new("value"));
        driver.OnSend = () =>
        {
            first.Send(value);
            throw new TimeoutException();
        };
        if (prompt)
            first.SendPrompt(value);
        else
            first.Send(value);
        second.Send(value);
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.ConnectionLoss, first.CloseReason);
        Assert.Single(driver.SentBatches);
        Assert.True(transport.Writer.IsIdle());
        Assert.Equal([Describe(value)], secondDriver.ReadFrames());
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_end_after_a_failed_delivery_write_and_release_the_binding()
    {
        var tracker = new TrackerChannel(
            transport,
            new EventRecorder([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        hub.RunReadyWork();
        driver.ReadFrames();
        var strategy = transport.RegisterStrategy(new FirstValue());
        tracker.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        tracker.SubmitDelivery(new Location(1, 2, 1));
        driver.OnSend = () => throw new ObjectDisposedException("stream");
        hub.RunReadyWork();
        Assert.Single(driver.SentBatches);
        Assert.Equal(1, strategy.ReleaseCount);
        Assert.Equal(ErrorCode.ConnectionLoss, tracker.CloseReason);
        Assert.True(transport.Writer.IsIdle());
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_propagate_an_unexpected_driver_error()
    {
        var failure = new ApplicationException();
        var channel = CreateChannel(transport, []);
        driver.OnSend = () => throw failure;
        Assert.Same(failure, Assert.Throws<ApplicationException>(() => hub.RunReadyWork()));
        Assert.Null(channel.CloseReason);
    }

    [Fact]
    public void should_propagate_an_application_error_from_the_ack_handler()
    {
        var channel = CreateChannel(transport, []);
        hub.RunReadyWork();
        var failure = new InvalidOperationException("application");
        channel.OnAck += _ => throw failure;
        Assert.Same(
            failure,
            Assert.Throws<InvalidOperationException>(() =>
                transport.Receive(FixtureSetup.CreateOpenBatch())
            )
        );
        Assert.Null(transport.EndReason);
        Assert.Equal(1u, channel.Connection);
    }
}
