using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Tests;

public class SessionTests : SessionSetup
{
    [Fact]
    public void should_describe_the_accepted_connection()
    {
        var session = observer.GetSession();
        Assert.True(session.IsCurrent);
        Assert.Equal(observer.Connection, session.Connection);
        Assert.Equal((1, 1), (session.Version.Major, session.Version.Minor));
        Assert.Equal(ChannelOptions.DefaultMaxMessage, session.MaxMessage);
    }

    [Fact]
    public void should_deliver_a_custom_strategy_in_the_client_direction()
    {
        var session = observer.GetSession();
        session.Bind<SingleValue, int>(Position.MessageType, 80);
        session.Offer(new Position(1, "first"));
        session.Offer(new Position(1, "second"));
        Assert.False(session.Invalidate(Position.MessageType, 2));
        session.Flush();
        pair.Transports.Run();
        Assert.Equal(["position:1:second"], pair.Received);
    }

    [Fact]
    public void should_reject_messages_that_the_client_does_not_send()
    {
        var session = observer.GetSession();
        Assert.Throws<ArgumentException>(() =>
            session.Bind<SingleValue, int>(Status.MessageType, 80)
        );
        Assert.Throws<ArgumentException>(() => session.Offer(new Status("foreign", 1)));
        Assert.Throws<ArgumentException>(() => session.Invalidate(Status.MessageType, 1));
        Assert.Throws<ChannelException>(() =>
            session.Bind<SingleValue, int>(Event.MessageType, 80)
        );
        Assert.Throws<ChannelException>(() => session.Offer(new Position(1, "unbound")));
    }

    [Fact]
    public void should_not_reach_a_later_connection_with_the_same_number()
    {
        var stale = observer.GetSession();
        stale.Bind<SingleValue, int>(Position.MessageType, 80);
        stale.Offer(new Position(1, "stale"));
        var session = Reconnect().GetSession();
        Assert.Equal(stale.Connection, session.Connection);
        Assert.False(stale.IsCurrent);
        Assert.Equal(1, strategy.ReleaseCount);
        session.Bind<SingleValue, int>(Position.MessageType, 80);
        session.Offer(new Position(1, "current"));

        Assert.Throws<ChannelException>(() =>
            stale.Bind<SingleValue, int>(Position.MessageType, 80)
        );
        Assert.Throws<ChannelException>(() => stale.Offer(new Position(1, "late")));
        Assert.False(stale.Invalidate(Position.MessageType, 1));
        stale.Flush();
        pair.Transports.Run();
        Assert.Empty(pair.Received);

        session.Flush();
        pair.Transports.Run();
        Assert.Equal(["position:1:current"], pair.Received);
    }

    [Fact]
    public void should_release_a_binding_whose_connection_ends_in_the_strategy()
    {
        var session = observer.GetSession();
        strategy.OnBind = () => observer.Close();
        Assert.Throws<ChannelException>(() =>
            session.Bind<SingleValue, int>(Position.MessageType, 80)
        );
        Assert.Equal(1, strategy.ReleaseCount);
    }

    [Fact]
    public void should_keep_the_previous_value_if_the_strategy_fails()
    {
        var session = observer.GetSession();
        session.Bind<SingleValue, int>(Position.MessageType, 80);
        session.Offer(new Position(1, "previous"));
        strategy.OnOffer = () => throw new InvalidOperationException("strategy");
        Assert.Throws<InvalidOperationException>(() => session.Offer(new Position(1, "failed")));
        session.Flush();
        pair.Transports.Run();
        Assert.Equal(["position:1:previous"], pair.Received);
    }
}
