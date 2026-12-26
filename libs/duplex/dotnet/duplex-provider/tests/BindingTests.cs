using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public class BindingTests : BindingSetup
{
    [Fact]
    public void should_require_persistence_to_register_a_strategy()
    {
        var adapter = new MemoryDriver { Capabilities = Capabilities.None };
        using var owner = Transport.Prepare(hub, adapter);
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
        var peerDriver = new QueuingDriver();
        var peer = new Transport(hub, peerDriver);
        var tracker = new TrackerChannel(
            peer,
            new EventRecorder([]),
            new ChannelOptions { HealthCheck = new HealthCheck(100, 0, 0) }
        );
        hub.RunReadyWork();
        peer.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        hub.RunReadyWork();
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
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.Overload, tracker.CloseReason);
        if (stage is "blocked" or "disconnect" or "end")
        {
            Assert.Equal(["end:Timeout"], events);
            Assert.Empty(peerDriver.SentBatches);
            Assert.NotNull(peer.Endpoints.Find(Tracking.Definition.ChannelId, Role.Provider));
            if (stage == "disconnect")
                peer.Disconnect();
            peerDriver.QueuedBytes = 0;
            now = 10;
            hub.RunReadyWork();
        }
        Assert.Equal(["end:Timeout", "close:Overload"], events);
        Assert.Null(peer.Endpoints.Find(Tracking.Definition.ChannelId, Role.Provider));
        if (stage == "disconnect")
            Assert.Empty(peerDriver.SentBatches);
        else if (stage == "afterCommit")
            Assert.Equal(["Close(Timeout)"], peerDriver.ReadFrames());
        else
            Assert.Equal(["Close(Overload)"], peerDriver.ReadFrames());
        now = 20;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_report_connection_loss_to_sends_from_transport_release()
    {
        var first = transport.RegisterStrategy(new CallbackStrategy());
        channel.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
        ChannelException? failure = null;
        first.OnRelease = () =>
            failure = Assert.Throws<ChannelException>(() =>
                channel.SendPrompt(new Notice("released"))
            );
        transport.Disconnect();
        Assert.Equal(ChannelExceptionKind.ChannelEnd, failure?.Kind);
        Assert.Equal(ErrorCode.ConnectionLoss, failure?.Code);
        Assert.Equal(ErrorCode.ConnectionLoss, channel.CloseReason);
    }

    [Theory]
    [InlineData("disconnect")]
    [InlineData("close")]
    [InlineData("open")]
    public void should_publish_end_before_a_lifecycle_change_during_strategy_release(
        string operation
    )
    {
        var first = transport.RegisterStrategy(new CallbackStrategy());
        channel.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
        var events = new List<string>();
        channel.OnEnd += reason => events.Add($"end:{reason}");
        channel.OnClose += reason => events.Add($"close:{reason}");
        channel.OnAck += _ => events.Add("ack");
        first.OnRelease = () =>
        {
            if (operation == "disconnect")
                transport.Disconnect();
            else if (operation == "close")
                channel.Close(ErrorCode.Timeout);
            else
                transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        };
        transport.Receive(close);
        hub.RunReadyWork();
        Assert.Equal(1, first.ReleaseCount);
        if (operation == "open")
        {
            Assert.Equal(["end:Denial", "ack"], events);
            Assert.Equal(1u, channel.Connection);
            Assert.Equal(["Ack"], driver.ReadFrames());
        }
        else
        {
            var reason = operation == "disconnect" ? ErrorCode.ConnectionLoss : ErrorCode.Timeout;
            Assert.Equal(["end:Denial", $"close:{reason}"], events);
            Assert.Null(channel.Connection);
            Assert.Null(transport.Endpoints.Find(Tracking.Definition.ChannelId, Role.Provider));
        }
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_stop_selecting_without_progress_and_preserve_other_output(bool invalidHandle)
    {
        var empty = transport.RegisterStrategy(new CallbackStrategy(invalidHandle));
        channel.BindDelivery<CallbackStrategy, int>(Location.MessageType, 80);
        channel.OfferDelivery(new Location(1, 2, 1));
        hub.RunReadyWork();
        Assert.Equal(1, empty.Attempts);
        Assert.False(hub.RunReadyWork());
        Assert.Empty(driver.SentBatches);
        channel.Send(new Notice("ordered"));
        channel.OfferDelivery(new Status("ready", 1));
        channel.FlushDelivery();
        hub.RunReadyWork();
        Assert.Equal(1, strategy.GetStats().Committed);
        Assert.Equal(2, driver.ReadFrames().Count);
        Assert.False(hub.RunReadyWork());
        empty.CanSelect = true;
        channel.FlushDelivery();
        hub.RunReadyWork();
        Assert.Equal(1, empty.Committed);
        Assert.Single(driver.ReadFrames());
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_release_the_route_without_unregistering_the_strategy()
    {
        var protocol = CreatePeerProtocol(Tracking.Definition);
        var otherChannel = new PeerChannel(transport, protocol);
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch(protocol));
        hub.RunReadyWork();
        driver.ReadFrames();
        Assert.Equal(channel.Connection, otherChannel.Connection);
        otherChannel.BindDelivery<Snapshots, SnapshotOptions>(Status.MessageType, options);
        channel.OfferDelivery(new Status("first", 1));
        otherChannel.OfferDelivery(new Status("sibling", 1));
        Assert.Equal(2, strategy.GetStats().PendingKeys);
        channel.OnEnd += _ =>
        {
            Assert.Equal(1, strategy.GetStats().PendingKeys);
            transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
            channel.BindDelivery<Snapshots, SnapshotOptions>(Status.MessageType, options);
        };
        transport.Receive(close);
        Assert.Equal(channel.Connection, otherChannel.Connection);
        Assert.Equal(DeliveryStatus.Stored, channel.OfferDelivery(new Status("new", 1)));
        Assert.Equal(DeliveryStatus.Replaced, otherChannel.OfferDelivery(new Status("update", 1)));
        Assert.Equal(2, strategy.GetStats().PendingKeys);
        Assert.Equal(1, strategy.GetStats().Invalidated);
        channel.FlushDelivery();
        otherChannel.FlushDelivery();
        hub.RunReadyWork();
        Assert.Equal(2, strategy.GetStats().Committed);
        Assert.Equal(2, driver.ReadFrames().Count(frame => frame.StartsWith("Message(")));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_stop_a_selection_if_the_strategy_ends_the_transport(bool disconnect)
    {
        var first = transport.RegisterStrategy(new FirstValue());
        channel.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        channel.OfferDelivery(new Location(1, 2, 1));
        first.OnSelection = () =>
        {
            if (disconnect)
                transport.Disconnect();
            else
                transport.CloseAll(ErrorCode.Denial);
        };
        hub.RunReadyWork();
        Assert.True(transport.Writer.IsIdle());
        Assert.Equal(1, first.ReleaseCount);
        if (disconnect)
            Assert.Empty(driver.SentBatches);
        else
            Assert.Collection(
                driver.ReadFrames(),
                value => Assert.StartsWith("Message(", value),
                value => Assert.Equal("Close(Denial)", value)
            );
    }

    [Fact]
    public void should_release_a_stale_bind_without_overwriting_its_replacement()
    {
        var first = transport.RegisterStrategy(new FirstValue());
        first.OnBind = () =>
        {
            transport.Receive(close);
            transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
            channel.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        };
        var error = Assert.Throws<ChannelException>(() =>
            channel.BindDelivery<FirstValue, int>(Location.MessageType, 80)
        );
        Assert.Equal(ChannelExceptionKind.Unavailable, error.Kind);
        Assert.Equal(1, first.ReleaseCount);
        Assert.Equal(DeliveryStatus.Stored, channel.OfferDelivery(new Location(1, 2, 1)));
        transport.Disconnect();
        Assert.Equal(2, first.ReleaseCount);
        Assert.Null(first.Pending);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_reject_a_stale_offer_after_route_reuse(bool duringEncoding)
    {
        Action replace = () =>
        {
            transport.Receive(close);
            transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
            channel.BindDelivery<Snapshots, SnapshotOptions>(Status.MessageType, options);
        };
        if (duringEncoding)
            codec.OnEncode = replace;
        else
            driver.OnCapacity = replace;
        var error = Assert.Throws<ChannelException>(() =>
            channel.OfferDelivery(new Status("stale", 1))
        );
        Assert.Equal(ChannelExceptionKind.Unavailable, error.Kind);
        Assert.Equal(0, strategy.GetStats().PendingKeys);
        Assert.Equal(DeliveryStatus.Stored, channel.OfferDelivery(new Status("replacement", 1)));
    }
}
