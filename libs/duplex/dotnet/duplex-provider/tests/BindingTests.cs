using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public class BindingTests
{
    [Fact]
    public void should_require_persistence_to_register_a_strategy()
    {
        var fixture = new BindingSetup();
        var adapter = new MemoryDriver { Capabilities = Capabilities.None };
        using var owner = Transport.Prepare(fixture.hub, adapter);
        adapter.Capabilities = Capabilities.Persistent;
        Assert.Throws<ChannelException>(() => owner.Transport.RegisterStrategy(new FirstValue()));
    }

    [Theory]
    [InlineData("release")]
    [InlineData("capacity")]
    [InlineData("blocked")]
    [InlineData("disconnect")]
    [InlineData("end")]
    [InlineData("afterCommit")]
    public void should_notify_the_peer_when_timeout_cleanup_closes_the_channel(string stage)
    {
        var fixture = new BindingSetup();
        var peerDriver = new QueuingDriver();
        var peer = new Transport(fixture.hub, peerDriver);
        var tracker = new TrackerChannel(
            peer,
            new EventRecorder([]),
            new ChannelOptions { HealthCheck = new HealthCheck(100, 0, 0) }
        );
        fixture.hub.RunReadyWork();
        peer.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        fixture.hub.RunReadyWork();
        peerDriver.ReadFrames();
        var first = peer.RegisterStrategy(new CallbackStrategy());
        tracker.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
        var events = new List<string>();
        tracker.OnEnd += reason =>
        {
            events.Add($"end:{reason}");
            if (stage is "end" or "afterCommit")
                tracker.Close(ErrorCode.Overload);
        };
        tracker.OnClose += reason => events.Add($"close:{reason}");
        first.OnRelease = () =>
        {
            if (stage is "blocked" or "disconnect" or "end")
                peerDriver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            if (stage == "capacity")
                // Release checks strategy readiness before the timeout write checks capacity.
                peerDriver.OnCapacity = () =>
                    peerDriver.OnCapacity = () => tracker.Close(ErrorCode.Overload);
            else if (stage is not ("end" or "afterCommit"))
                tracker.Close(ErrorCode.Overload);
        };
        tracker.RunHealthCheck();
        fixture.hub.RunReadyWork();
        Assert.Equal(ErrorCode.Overload, tracker.CloseReason);
        if (stage is "blocked" or "disconnect" or "end")
        {
            Assert.Equal(["end:Timeout"], events);
            Assert.Empty(peerDriver.SentBatches);
            Assert.NotNull(peer.Endpoints.Find(Tracking.Definition.ChannelId, Role.Provider));
            if (stage == "disconnect")
                peer.Disconnect();
            peerDriver.QueuedBytes = 0;
            fixture.now = 10;
            fixture.hub.RunReadyWork();
        }
        Assert.Equal(["end:Timeout", "close:Overload"], events);
        Assert.Null(peer.Endpoints.Find(Tracking.Definition.ChannelId, Role.Provider));
        if (stage == "disconnect")
            Assert.Empty(peerDriver.SentBatches);
        else if (stage == "afterCommit")
            Assert.Equal(["Close(Timeout)"], peerDriver.ReadFrames());
        else
            Assert.Equal(["Close(Overload)"], peerDriver.ReadFrames());
        fixture.now = 20;
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_fail_release_callback_sends()
    {
        var fixture = new BindingSetup();
        var first = fixture.transport.RegisterStrategy(new CallbackStrategy());
        fixture.channel.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
        ChannelException? failure = null;
        first.OnRelease = () =>
            failure = Assert.Throws<ChannelException>(() =>
                fixture.channel.SendPrompt(new Notice("released"))
            );
        fixture.transport.Disconnect();
        Assert.Equal(ChannelExceptionKind.ChannelEnd, failure?.Kind);
        Assert.Equal(ErrorCode.ConnectionLoss, failure?.Code);
        Assert.Equal(ErrorCode.ConnectionLoss, fixture.channel.CloseReason);
    }

    [Theory]
    [InlineData("disconnect")]
    [InlineData("close")]
    [InlineData("open")]
    public void should_publish_end_before_a_lifecycle_change_during_strategy_release(
        string operation
    )
    {
        var fixture = new BindingSetup();
        var first = fixture.transport.RegisterStrategy(new CallbackStrategy());
        fixture.channel.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
        var events = new List<string>();
        fixture.channel.OnEnd += reason => events.Add($"end:{reason}");
        fixture.channel.OnClose += reason => events.Add($"close:{reason}");
        fixture.channel.OnAck += _ => events.Add("ack");
        first.OnRelease = () =>
        {
            if (operation == "disconnect")
                fixture.transport.Disconnect();
            else if (operation == "close")
                fixture.channel.Close(ErrorCode.Timeout);
            else
                fixture.transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        };
        fixture.transport.Receive(fixture.close);
        fixture.hub.RunReadyWork();
        Assert.Equal(1, first.ReleaseCount);
        if (operation == "open")
        {
            Assert.Equal(["end:Denial", "ack"], events);
            Assert.Equal(1u, fixture.channel.Connection);
            Assert.Equal(["Ack"], fixture.driver.ReadFrames());
        }
        else
        {
            var reason = operation == "disconnect" ? ErrorCode.ConnectionLoss : ErrorCode.Timeout;
            Assert.Equal(["end:Denial", $"close:{reason}"], events);
            Assert.Null(fixture.channel.Connection);
            Assert.Null(
                fixture.transport.Endpoints.Find(Tracking.Definition.ChannelId, Role.Provider)
            );
        }
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_stop_selecting_without_progress_and_preserve_other_output(bool invalidHandle)
    {
        var fixture = new BindingSetup();
        var empty = fixture.transport.RegisterStrategy(new CallbackStrategy(invalidHandle));
        fixture.channel.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
        fixture.channel.SubmitDelivery(new Location(1, 2, 1));
        fixture.hub.RunReadyWork();
        Assert.Equal(1, empty.Attempts);
        Assert.False(fixture.hub.RunReadyWork());
        Assert.Empty(fixture.driver.SentBatches);
        fixture.channel.Send(new Notice("ordered"));
        fixture.channel.SubmitDelivery(new Status("ready", 1));
        fixture.channel.FlushDelivery();
        fixture.hub.RunReadyWork();
        Assert.Equal(1, fixture.strategy.GetStats().Committed);
        Assert.Equal(2, fixture.driver.ReadFrames().Count);
        Assert.False(fixture.hub.RunReadyWork());
        empty.CanSelect = true;
        fixture.channel.FlushDelivery();
        fixture.hub.RunReadyWork();
        Assert.Equal(1, empty.Committed);
        Assert.Single(fixture.driver.ReadFrames());
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_release_the_route_without_unregistering_the_strategy()
    {
        var fixture = new BindingSetup();
        var protocol = CreatePeerProtocol(Tracking.Definition);
        var otherChannel = new PeerChannel(fixture.transport, protocol);
        fixture.hub.RunReadyWork();
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch(protocol));
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();
        Assert.Equal(fixture.channel.Connection, otherChannel.Connection);
        otherChannel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
            Status.MessageType,
            fixture.options
        );
        fixture.channel.SubmitDelivery(new Status("first", 1));
        otherChannel.SubmitDelivery(new Status("sibling", 1));
        Assert.Equal(2, fixture.strategy.GetStats().PendingKeys);
        fixture.channel.OnEnd += _ =>
        {
            Assert.Equal(1, fixture.strategy.GetStats().PendingKeys);
            fixture.transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
            fixture.channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
                Status.MessageType,
                fixture.options
            );
        };
        fixture.transport.Receive(fixture.close);
        Assert.Equal(fixture.channel.Connection, otherChannel.Connection);
        Assert.Equal(DeliveryStatus.Stored, fixture.channel.SubmitDelivery(new Status("new", 1)));
        Assert.Equal(DeliveryStatus.Replaced, otherChannel.SubmitDelivery(new Status("update", 1)));
        Assert.Equal(2, fixture.strategy.GetStats().PendingKeys);
        Assert.Equal(1, fixture.strategy.GetStats().Invalidated);
        fixture.channel.FlushDelivery();
        otherChannel.FlushDelivery();
        fixture.hub.RunReadyWork();
        Assert.Equal(2, fixture.strategy.GetStats().Committed);
        Assert.Equal(2, fixture.driver.ReadFrames().Count(frame => frame.StartsWith("Message(")));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_stop_a_selection_if_the_strategy_ends_the_transport(bool disconnect)
    {
        var fixture = new BindingSetup();
        var first = fixture.transport.RegisterStrategy(new FirstValue());
        fixture.channel.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        fixture.channel.SubmitDelivery(new Location(1, 2, 1));
        first.OnSelection = () =>
        {
            if (disconnect)
                fixture.transport.Disconnect();
            else
                fixture.transport.CloseAll(ErrorCode.Denial);
        };
        fixture.hub.RunReadyWork();
        Assert.True(fixture.transport.Writer.IsIdle());
        Assert.Equal(1, first.ReleaseCount);
        if (disconnect)
            Assert.Empty(fixture.driver.SentBatches);
        else
            Assert.Collection(
                fixture.driver.ReadFrames(),
                value => Assert.StartsWith("Message(", value),
                value => Assert.Equal("Close(Denial)", value)
            );
    }

    [Fact]
    public void should_release_a_stale_bind_without_overwriting_its_replacement()
    {
        var fixture = new BindingSetup();
        var first = fixture.transport.RegisterStrategy(new FirstValue());
        first.OnBind = () =>
        {
            fixture.transport.Receive(fixture.close);
            fixture.transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
            fixture.channel.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        };
        var error = Assert.Throws<ChannelException>(() =>
            fixture.channel.BindDelivery<FirstValue, int>(Location.MessageType, 80)
        );
        Assert.Equal(ChannelExceptionKind.Unavailable, error.Kind);
        Assert.Equal(1, first.ReleaseCount);
        Assert.Equal(DeliveryStatus.Stored, fixture.channel.SubmitDelivery(new Location(1, 2, 1)));
        fixture.transport.Disconnect();
        Assert.Equal(2, first.ReleaseCount);
        Assert.Null(first.Pending);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_reject_a_stale_submission_after_route_reuse(bool duringEncoding)
    {
        var fixture = new BindingSetup();
        Action replace = () =>
        {
            fixture.transport.Receive(fixture.close);
            fixture.transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
            fixture.channel.BindDelivery<SnapshotStrategy, SnapshotOptions>(
                Status.MessageType,
                fixture.options
            );
        };
        if (duringEncoding)
            fixture.codec.OnEncode = replace;
        else
            fixture.driver.OnCapacity = replace;
        var error = Assert.Throws<ChannelException>(() =>
            fixture.channel.SubmitDelivery(new Status("stale", 1))
        );
        Assert.Equal(ChannelExceptionKind.Unavailable, error.Kind);
        Assert.Equal(0, fixture.strategy.GetStats().PendingKeys);
        Assert.Equal(
            DeliveryStatus.Stored,
            fixture.channel.SubmitDelivery(new Status("replacement", 1))
        );
    }
}
