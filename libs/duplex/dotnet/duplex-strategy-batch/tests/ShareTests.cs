using static Typeport.Duplex.Strategy.Batch.Tests.Flush;

namespace Typeport.Duplex.Strategy.Batch.Tests;

public class ShareTests
{
    [Fact]
    public void should_round_each_share_down()
    {
        var share = BatchBytes / 3;
        var flush = new Flush(new("a", share, 1), new("b", share, 1), new("c", share, 1));

        var slices = flush.CommitNext();

        Assert.Equal(["a", "b", "c"], slices.Select(slice => slice.Route));
        Assert.All(slices, slice => Assert.Equal((0, share), (slice.Start, slice.End)));
    }

    [Fact]
    public void should_send_a_first_frame_that_exceeds_its_share()
    {
        const int size = MinFragmentBytes - 1;
        var outboxes = "abcdefgh".Select(name => new MetadataOutbox($"{name}", size, 1)).ToArray();

        var slices = new Flush(outboxes).CommitNext();

        Assert.True(size > BatchBytes / outboxes.Length);
        Assert.Equal(outboxes.Length, slices.Count);
        Assert.All(
            slices,
            slice =>
                Assert.Equal((0, size, FragmentPiece.None), (slice.Start, slice.End, slice.Piece))
        );
    }

    [Fact]
    public void should_send_runs_in_order_with_the_start_of_their_last_frame()
    {
        var outbox = new MetadataOutbox("a", 10, 20);
        outbox.AddFrame(30, startsRun: true);

        var slices = new Flush(outbox).CommitNext();

        Assert.Equal(
            [(0, 30, 10), (30, 60, 30)],
            slices.Select(slice => (slice.Start, slice.End, slice.LastFrameStart))
        );
        Assert.Null(outbox.FrontRun);
    }

    [Fact]
    public void should_reuse_the_slices_of_earlier_batches()
    {
        var flush = new Flush(new MetadataOutbox("a", BatchBytes, 10));
        var slices = flush.Planner.Slices;

        flush.CommitNext();
        flush.CommitNext();

        Assert.Same(slices, flush.Planner.Slices);
        Assert.Equal((BatchBytes, BatchBytes + 10), (slices[0].Start, slices[0].End));
        Assert.Single(slices);
    }

    [Fact]
    public void should_write_a_single_run_of_up_to_a_batch_directly()
    {
        var planner = new BatchPlanner<string>();
        var separate = new MetadataOutbox("a", 10);
        separate.AddFrame(10, startsRun: true);

        Assert.Equal(BatchBytes, planner.TargetBytes);
        Assert.True(planner.CanWriteDirectly(new MetadataOutbox("a", BatchBytes)));
        Assert.False(planner.CanWriteDirectly(new MetadataOutbox("a", BatchBytes + 1)));
        Assert.False(planner.CanWriteDirectly(separate));
    }
}
