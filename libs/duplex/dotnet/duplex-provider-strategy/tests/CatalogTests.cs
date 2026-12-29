using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Provider.Strategy.Tests;

public class CatalogTests : CatalogSetup
{
    [Fact]
    public void should_declare_only_messages_that_the_provider_sends()
    {
        Assert.True(catalog.Declares(Notice.MessageType));
        Assert.False(catalog.Declares(TestSupport.Tracking.Client.Notice.MessageType));
        Assert.False(catalog.Declares(TestSupport.Tracking.Client.Position.MessageType));
        Assert.Throws<ArgumentException>(() => catalog.ValidateNotification(Position.MessageType));
        Assert.Throws<ArgumentException>(() => catalog.ValidateRequest(Notice.MessageType));
    }

    [Fact]
    public void should_separate_requests_from_notifications()
    {
        var calculator = new ProviderCatalog(Calculation.Definition);
        calculator.ValidateRequest(Confirm.MessageType);
        Assert.Throws<ArgumentException>(() =>
            calculator.ValidateNotification(Confirm.MessageType)
        );
    }

    [Fact]
    public void should_support_snapshots_of_the_accepted_version()
    {
        Assert.True(catalog.SupportsSnapshot(Status.MessageType, session));
        Assert.False(catalog.SupportsSnapshot(Notice.MessageType, session));
        Assert.False(catalog.SupportsSnapshot(Position.MessageType, session));
        Assert.False(catalog.SupportsSnapshot(Status.MessageType, new SendSession(2, 1)));
        Assert.Equal(
            Status.MessageType.Since == 0,
            catalog.SupportsSnapshot(Status.MessageType, new SendSession(1, 0))
        );
    }
}
