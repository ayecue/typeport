using Typeport.Duplex.Strategy;
using Position = Typeport.Duplex.TestSupport.Tracking.Client.Position;
using Status = Typeport.Duplex.TestSupport.Tracking.Provider.Status;

namespace Typeport.Duplex.Client.Strategy.Snapshot.Tests;

/// <summary>A client and a provider that share one transport and one registered strategy.</summary>
public class MixedRoleTests : MixedRoleSetup
{
    [Fact]
    public void should_register_the_strategy_once_for_both_roles() =>
        Assert.Throws<ChannelException>(() =>
            pair.Transports.Local.RegisterStrategy(new Snapshots(Limits))
        );

    [Fact]
    public void should_separate_equal_keys_of_both_roles()
    {
        var positions = BindPosition();
        var statuses = BindStatus();
        Assert.Equal(DeliveryStatus.Stored, positions.Offer(new Position(Key, "client")));
        Assert.Equal(DeliveryStatus.Stored, statuses.Offer(new Status("provider", Key)));
        Assert.Equal(2, strategy.GetStats().PendingKeys);
        Assert.True(positions.Invalidate(Key));
        Assert.Equal(1, strategy.GetStats().PendingKeys);
        positions.Offer(new Position(Key, "client"));
        positions.Flush();
        pair.Transports.Run();
        Assert.Equal(["position:7:client"], pair.Received);
        statuses.Flush();
        pair.Transports.Run();
        Assert.Equal(["position:7:client", "status:7:provider"], pair.Received);
    }

    [Fact]
    public void should_send_ordered_and_keyed_output_of_both_roles()
    {
        var positions = BindPosition();
        var statuses = BindStatus();
        observer.Send(new TestSupport.Tracking.Client.Event("ordered"));
        tracker.Send(new TestSupport.Tracking.Provider.Notice("ordered"));
        positions.Offer(new Position(Key, "keyed"));
        statuses.Offer(new Status("keyed", Key));
        positions.Flush();
        statuses.Flush();
        pair.Transports.Run();
        Assert.Equal(4, pair.Received.Count);
        Assert.True(
            pair.Received.IndexOf("event:ordered") < pair.Received.IndexOf("position:7:keyed")
        );
        Assert.True(
            pair.Received.IndexOf("notice:ordered") < pair.Received.IndexOf("status:7:keyed")
        );
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_let_only_one_role_store_the_last_bytes(bool clientFirst)
    {
        var positions = BindPosition();
        var statuses = BindStatus();
        positions.Offer(new Position(Key, "x"));
        var bytes = strategy.GetStats().PendingBytes;
        positions.Invalidate(Key);
        pair.Transports.Driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes - 2 * bytes + 1;

        Action first = () => positions.Offer(new Position(Key, "x"));
        Action second = () => statuses.Offer(new Status("x", Key));
        if (!clientFirst)
            (first, second) = (second, first);
        first();
        var error = Assert.Throws<ChannelException>(second);
        Assert.Equal(ErrorCode.Overload, error.Code);
        Assert.Equal(1, strategy.GetStats().PendingKeys);

        Assert.True(clientFirst ? positions.Invalidate(Key) : statuses.Invalidate(Key));
        second();
        positions.Flush();
        statuses.Flush();
        pair.Transports.Unblock();
        pair.Transports.Advance(10);
        Assert.Equal([clientFirst ? "status:7:x" : "position:7:x"], pair.Received);
    }

    [Fact]
    public void should_apply_the_deadlines_of_each_role()
    {
        var positions = BindPosition(interval: 10);
        var statuses = BindStatus(maxAge: 20);
        positions.Offer(new Position(Key, "timed"));
        statuses.Offer(new Status("expired", Key));
        pair.Transports.Advance(9);
        Assert.Empty(pair.Received);
        pair.Transports.Advance(1);
        Assert.Equal(["position:7:timed"], pair.Received);
        pair.Transports.Advance(10);
        statuses.Flush();
        pair.Transports.Run();
        Assert.Equal(["position:7:timed"], pair.Received);
        Assert.Equal(1, strategy.GetStats().Expired);
    }

    [Fact]
    public void should_expire_values_of_both_roles_while_the_driver_is_full()
    {
        var positions = BindPosition(maxAge: 20, interval: 10);
        var statuses = BindStatus(interval: 10);
        positions.Offer(new Position(Key, "expired"));
        statuses.Offer(new Status("delayed", Key));
        pair.Transports.Block();
        pair.Transports.Advance(20);
        Assert.Empty(pair.Received);
        Assert.Equal(1, strategy.GetStats().Expired);
        pair.Transports.Unblock();
        pair.Transports.Advance(10);
        Assert.Equal(["status:7:delayed"], pair.Received);
    }

    [Fact]
    public void should_keep_the_values_of_one_role_when_the_other_ends()
    {
        var positions = BindPosition();
        var statuses = BindStatus();
        positions.Offer(new Position(Key, "ended"));
        statuses.Offer(new Status("current", Key));
        observer.Close();
        Assert.Throws<ChannelException>(() => positions.Offer(new Position(Key, "late")));
        Assert.Equal(1, strategy.GetStats().PendingKeys);
        statuses.Flush();
        pair.Transports.Run();
        Assert.Equal(["status:7:current"], pair.Received);
    }
}
