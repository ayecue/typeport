using static Typeport.Duplex.Strategy.Batch.Tests.Flush;

namespace Typeport.Duplex.Strategy.Batch.Tests;

public class ShareTests
{
    [Fact]
    public void should_round_each_share_down_and_keep_fragment_size_at_least_minimum()
    {
        var share = BatchBytes / 3;
        var flush = new Flush(new(share + 1), new(share + 1), new(share + 1));

        var grants = flush.PlanNext(consume: false);

        Assert.Equal([0, 1, 2], grants.Select(g => g.Outbox));
        Assert.All(
            grants,
            grant =>
            {
                Assert.Equal(share, grant.ByteBudget);
                Assert.Equal(share, grant.FragmentSize);
                Assert.Equal(MinFragmentBytes, grant.MinFragment);
                Assert.Null(grant.MaxFrames);
            }
        );
    }

    [Fact]
    public void should_floor_fragment_size_to_minimum_when_shares_are_small()
    {
        var outboxes = Enumerable.Range(0, 8).Select(_ => new MetadataOutbox(BatchBytes)).ToArray();

        var grants = new Flush(outboxes).PlanNext(consume: false);

        Assert.Equal(8, grants.Count);
        Assert.All(
            grants,
            grant =>
            {
                Assert.Equal(BatchBytes / 8, grant.ByteBudget);
                Assert.Equal(MinFragmentBytes, grant.FragmentSize);
                Assert.Equal(MinFragmentBytes, grant.MinFragment);
                Assert.Null(grant.MaxFrames);
            }
        );
    }

    [Fact]
    public void should_prune_drained_and_excluded_outboxes_on_subsequent_plans()
    {
        var flush = new Flush(new(100), new(BatchBytes * 2), new(BatchBytes * 2));

        var first = flush.PlanNext();
        Assert.Equal([0, 1, 2], first.Select(g => g.Outbox));

        flush.Exclude(1);
        var second = flush.PlanNext();

        var only = Assert.Single(second);
        Assert.Equal(2, only.Outbox);
        Assert.Equal(BatchBytes, only.ByteBudget);
        Assert.Equal(BatchBytes, only.FragmentSize);
    }

    [Fact]
    public void should_respect_custom_target_and_minimum_fragment_limits()
    {
        var strategy = new BatchStrategy(targetBytes: 8_192, minFragmentBytes: 2_048);

        Assert.Equal(8_192, strategy.TargetBytes);
        Assert.Equal(8_192, strategy.GetFlushThreshold(0));

        var grants = Flush
            .WithStrategy(strategy, new(10_000), new(10_000))
            .PlanNext(consume: false);
        Assert.Equal(2, grants.Count);
        Assert.All(
            grants,
            grant =>
            {
                Assert.Equal(4_096, grant.ByteBudget);
                Assert.Equal(4_096, grant.FragmentSize);
                Assert.Equal(2_048, grant.MinFragment);
            }
        );
    }
}
