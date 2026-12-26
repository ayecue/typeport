using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Provider.Strategy.Tests;

public class SessionTests : SessionSetup
{
    [Fact]
    public void should_describe_the_accepted_connection()
    {
        var session = tracker.GetSession();
        Assert.True(session.IsCurrent);
        Assert.Equal(tracker.Connection, session.Connection);
        Assert.Equal((1, 1), (session.Version.Major, session.Version.Minor));
        Assert.Equal(ChannelOptions.DefaultMaxMessage, session.MaxMessage);
    }

    [Fact]
    public void should_deliver_a_custom_strategy_in_the_provider_direction()
    {
        var session = tracker.GetSession();
        session.Bind<SingleValue, int>(Status.MessageType, 80);
        session.Offer(new Status("first", 1));
        session.Offer(new Status("second", 1));
        Assert.False(session.Invalidate(Status.MessageType, 2));
        session.Flush();
        pair.Transports.Run();
        Assert.Equal(["status:1:second"], pair.Received);
    }

    [Fact]
    public void should_reject_messages_that_the_provider_does_not_send()
    {
        var session = tracker.GetSession();
        Assert.Throws<ArgumentException>(() =>
            session.Bind<SingleValue, int>(Position.MessageType, 80)
        );
        Assert.Throws<ArgumentException>(() => session.Offer(new Position(1, "foreign")));
        Assert.Throws<ArgumentException>(() => session.Invalidate(Position.MessageType, 1));
        Assert.Throws<ChannelException>(() =>
            session.Bind<SingleValue, int>(Notice.MessageType, 80)
        );
        Assert.Throws<ChannelException>(() => session.Offer(new Status("unbound", 1)));
    }

    [Fact]
    public void should_not_reach_a_later_connection_with_the_same_number()
    {
        var stale = tracker.GetSession();
        stale.Bind<SingleValue, int>(Status.MessageType, 80);
        stale.Offer(new Status("stale", 1));
        var session = Reconnect().GetSession();
        Assert.Equal(stale.Connection, session.Connection);
        Assert.False(stale.IsCurrent);
        Assert.Equal(1, strategy.ReleaseCount);
        session.Bind<SingleValue, int>(Status.MessageType, 80);
        session.Offer(new Status("current", 1));

        Assert.Throws<ChannelException>(() => stale.Bind<SingleValue, int>(Status.MessageType, 80));
        Assert.Throws<ChannelException>(() => stale.Offer(new Status("late", 1)));
        Assert.False(stale.Invalidate(Status.MessageType, 1));
        stale.Flush();
        pair.Transports.Run();
        Assert.Empty(pair.Received);

        session.Flush();
        pair.Transports.Run();
        Assert.Equal(["status:1:current"], pair.Received);
    }

    [Fact]
    public void should_release_a_binding_whose_connection_ends_in_the_strategy()
    {
        var session = tracker.GetSession();
        strategy.OnBind = () => tracker.Close();
        Assert.Throws<ChannelException>(() =>
            session.Bind<SingleValue, int>(Status.MessageType, 80)
        );
        Assert.Equal(1, strategy.ReleaseCount);
    }

    [Fact]
    public void should_keep_the_previous_value_if_the_strategy_fails()
    {
        var session = tracker.GetSession();
        session.Bind<SingleValue, int>(Status.MessageType, 80);
        session.Offer(new Status("previous", 1));
        strategy.OnOffer = () => throw new InvalidOperationException("strategy");
        Assert.Throws<InvalidOperationException>(() => session.Offer(new Status("failed", 1)));
        session.Flush();
        pair.Transports.Run();
        Assert.Equal(["status:1:previous"], pair.Received);
    }
}
