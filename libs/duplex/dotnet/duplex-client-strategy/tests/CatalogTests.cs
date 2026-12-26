using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Tests;

public class CatalogTests : CatalogSetup
{
    [Fact]
    public void should_declare_only_messages_that_the_client_sends()
    {
        Assert.True(catalog.Declares(Event.MessageType));
        Assert.False(catalog.Declares(TestSupport.Tracking.Provider.Event.MessageType));
        Assert.False(catalog.Declares(TestSupport.Tracking.Provider.Status.MessageType));
        Assert.Throws<ArgumentException>(() => catalog.ValidateNotification(Status.MessageType));
        Assert.Throws<ArgumentException>(() => catalog.ValidateRequest(Event.MessageType));
    }

    [Fact]
    public void should_separate_requests_from_notifications()
    {
        Assert.True(catalog.Declares(Echo.MessageType));
        Assert.False(catalog.SupportsSnapshot(Echo.MessageType, session));
        catalog.ValidateRequest(Echo.MessageType);
        Assert.Throws<ArgumentException>(() => catalog.ValidateNotification(Echo.MessageType));
    }

    [Fact]
    public void should_support_snapshots_of_the_accepted_version()
    {
        Assert.True(catalog.SupportsSnapshot(Position.MessageType, session));
        Assert.False(catalog.SupportsSnapshot(Event.MessageType, session));
        Assert.False(catalog.SupportsSnapshot(Status.MessageType, session));
        Assert.False(catalog.SupportsSnapshot(Position.MessageType, new SendSession(2, 1)));
        Assert.Equal(
            Position.MessageType.Since == 0,
            catalog.SupportsSnapshot(Position.MessageType, new SendSession(1, 0))
        );
    }
}
