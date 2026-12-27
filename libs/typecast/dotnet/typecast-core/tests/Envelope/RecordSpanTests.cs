using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Core.Tests.Envelope;

public sealed class RecordSpanTests
{
    [Fact]
    public void should_assign_start_end_and_next_in_parameter_order()
    {
        var span = new RecordSpan(5, 120, 130);

        Assert.Equal(5, span.Start);
        Assert.Equal(120, span.End);
        Assert.Equal(130, span.Next);
    }

    [Fact]
    public void should_default_all_offsets_to_zero()
    {
        var span = default(RecordSpan);

        Assert.Equal(0, span.Start);
        Assert.Equal(0, span.End);
        Assert.Equal(0, span.Next);
    }

    [Theory]
    [InlineData(0, 0, 4)]
    [InlineData(100, 100, 108)]
    [InlineData(int.MaxValue - 10, int.MaxValue, int.MaxValue)]
    public void should_represent_empty_and_boundary_offsets(int start, int end, int next)
    {
        var span = new RecordSpan(start, end, next);

        Assert.Equal(start, span.Start);
        Assert.Equal(end, span.End);
        Assert.Equal(next, span.Next);
    }

    [Fact]
    public void should_copy_values_by_value()
    {
        var original = new RecordSpan(1, 9, 12);

        var copy = original;

        Assert.Equal(original.Start, copy.Start);
        Assert.Equal(original.End, copy.End);
        Assert.Equal(original.Next, copy.Next);
    }
}
