using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Provider.Strategy.Batch.Tests;

public class PolicyTests
{
    [Fact]
    public void should_leave_the_declared_limit_to_the_client()
    {
        var policy = new ProviderBatchPolicy(TestSupport.Tracking.Provider.Tracking.Definition);
        var description = policy.DescribeNotification(Status.MessageType, true);
        Assert.Equal(Status.MessageType.Id, description.MessageId);
        Assert.True(description.IsPrompt);
        Assert.Equal(long.MaxValue, description.BodyLimit);
        Assert.Throws<ArgumentException>(() =>
            policy.DescribeNotification(Event.MessageType, false)
        );
        Assert.Throws<ArgumentException>(() => policy.DescribeRequest(Notice.MessageType));
    }

    [Fact]
    public void should_select_the_encoding_of_queued_messages()
    {
        var policy = new ProviderBatchPolicy(TestSupport.Tracking.Provider.Tracking.Definition);
        var current = new SendSession(1, 1);
        var earlier = new SendSession(1, 0);
        Assert.Equal(PendingEncoding.Copy, policy.SelectPending(Notice.MessageType, current));
        Assert.Equal(PendingEncoding.Encode, policy.SelectPending(Notice.MessageType, earlier));
        Assert.Equal(
            Status.MessageType.Since == 0 ? PendingEncoding.Encode : PendingEncoding.Unavailable,
            policy.SelectPending(Status.MessageType, earlier)
        );
        Assert.Equal(
            PendingEncoding.Unavailable,
            policy.SelectPending(Notice.MessageType, new SendSession(2, 1))
        );
        Assert.Equal(
            PendingEncoding.Unavailable,
            policy.SelectPending(Position.MessageType, current)
        );
    }
}
