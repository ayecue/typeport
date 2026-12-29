namespace Typeport.Duplex.Strategy.Tests;

public sealed class OutboxGrantTests
{
    [Fact]
    public void should_construct_budget_grants_with_unbounded_frames()
    {
        var grant = OutboxGrant.Budget(3, 16_384, 32_768, 8_192);

        Assert.Equal(3, grant.Outbox);
        Assert.Equal(16_384, grant.ByteBudget);
        Assert.Equal(32_768, grant.FragmentSize);
        Assert.Equal(8_192, grant.MinFragment);
        Assert.Null(grant.MaxFrames);
    }

    [Fact]
    public void should_construct_single_frame_grants_with_max_frames_one()
    {
        var grant = OutboxGrant.SingleFrame(2, 4_096);

        Assert.Equal(2, grant.Outbox);
        Assert.Equal(4_096, grant.ByteBudget);
        Assert.Equal(4_096, grant.FragmentSize);
        Assert.Equal(1, grant.MinFragment);
        Assert.Equal(1, grant.MaxFrames);
    }

    [Fact]
    public void should_compare_grants_by_value()
    {
        var first = new OutboxGrant(1, 512, 1024, 256, 4);
        var equal = new OutboxGrant(1, 512, 1024, 256, 4);
        var different = new OutboxGrant(1, 512, 1024, 256, 5);

        Assert.Equal(first, equal);
        Assert.True(first == equal);
        Assert.Equal(first.GetHashCode(), equal.GetHashCode());
        Assert.NotEqual(first, different);
        Assert.True(first != different);
    }
}
