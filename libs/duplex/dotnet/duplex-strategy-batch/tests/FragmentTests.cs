using static Typeport.Duplex.Strategy.Batch.Tests.Flush;

namespace Typeport.Duplex.Strategy.Batch.Tests;

public class FragmentTests
{
    [Theory]
    [InlineData(1)]
    [InlineData(BatchBytes)]
    public void should_split_a_large_frame_into_fragments(int rest)
    {
        var outbox = new MetadataOutbox("a", BatchBytes + rest);
        var flush = new Flush(outbox);

        var first = Assert.Single(flush.CommitNext());
        Assert.False(flush.Planner.CanWriteDirectly(outbox));
        var last = Assert.Single(flush.CommitNext());

        Assert.Equal(
            (0, BatchBytes, FragmentPiece.Continuation),
            (first.Start, first.End, first.Piece)
        );
        Assert.Equal(
            (BatchBytes, BatchBytes + rest, FragmentPiece.LastPiece),
            (last.Start, last.End, last.Piece)
        );
        Assert.Null(outbox.FrontRun);
    }

    [Theory]
    [InlineData(MinFragmentBytes, 2)]
    [InlineData(MinFragmentBytes - 1, 1)]
    public void should_fill_a_batch_with_a_fragment_of_at_least_the_minimum(int left, int count)
    {
        var first = BatchBytes - left;

        var slices = new Flush(new MetadataOutbox("a", first, 2 * BatchBytes)).CommitNext();

        Assert.Equal(count, slices.Count);
        Assert.Equal((0, first), (slices[0].Start, slices[0].End));
        Assert.All(
            slices.Skip(1),
            slice =>
                Assert.Equal(
                    (first, BatchBytes, FragmentPiece.Continuation),
                    (slice.Start, slice.End, slice.Piece)
                )
        );
    }

    [Fact]
    public void should_send_fragments_of_the_minimum_from_small_shares()
    {
        var outboxes = "abcdefgh".Select(name => new MetadataOutbox($"{name}", BatchBytes));

        var slices = new Flush([.. outboxes]).CommitNext();

        Assert.Equal(8, slices.Count);
        Assert.All(slices, slice => Assert.Equal((0, MinFragmentBytes), (slice.Start, slice.End)));
    }
}
