using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Batch.Tests;

public class PolicyTests
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_describe_messages_with_the_limit_of_the_client(bool validates)
    {
        var policy = new ClientBatchPolicy(
            TestSupport.Tracking.Client.Tracking.Definition,
            new ClientBatchOptions(validates)
        );
        long limit = validates ? Position.MessageType.Limit : long.MaxValue;
        var description = policy.DescribeNotification(Position.MessageType, true);
        Assert.Equal(Position.MessageType.Id, description.MessageId);
        Assert.True(description.IsPrompt);
        Assert.Equal(limit, description.BodyLimit);
        var request = policy.DescribeRequest(Echo.MessageType);
        Assert.False(request.IsPrompt);
        Assert.Equal(validates ? Echo.MessageType.Limit : long.MaxValue, request.BodyLimit);
        Assert.Throws<ArgumentException>(() =>
            policy.DescribeNotification(Notice.MessageType, false)
        );
    }

    [Fact]
    public void should_select_the_encoding_of_queued_messages()
    {
        var policy = new ClientBatchPolicy(
            TestSupport.Tracking.Client.Tracking.Definition,
            new ClientBatchOptions(true)
        );
        var current = new SendSession(1, 1);
        var earlier = new SendSession(1, 0);
        Assert.Equal(PendingEncoding.Copy, policy.SelectPending(Event.MessageType, current));
        Assert.Equal(PendingEncoding.Encode, policy.SelectPending(Event.MessageType, earlier));
        Assert.Equal(
            Position.MessageType.Since == 0 ? PendingEncoding.Encode : PendingEncoding.Unavailable,
            policy.SelectPending(Position.MessageType, earlier)
        );
        Assert.Equal(
            PendingEncoding.Unavailable,
            policy.SelectPending(Event.MessageType, new SendSession(2, 1))
        );
        Assert.Equal(
            PendingEncoding.Unavailable,
            policy.SelectPending(Status.MessageType, current)
        );
    }

    [Fact]
    public void should_reject_non_requests_and_report_snapshot_support()
    {
        var policy = new ClientBatchPolicy(
            TestSupport.Tracking.Client.Tracking.Definition,
            new ClientBatchOptions(true)
        );
        Assert.Throws<ArgumentException>(() => policy.DescribeRequest(Event.MessageType));
        Assert.True(policy.SupportsSnapshot(Position.MessageType, new SendSession(1, 1)));
        Assert.False(policy.SupportsSnapshot(Event.MessageType, new SendSession(1, 1)));
    }
}
