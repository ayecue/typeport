namespace Typeport.Duplex.Strategy.Tests;

public sealed class PlannedSliceTests
{
    [Theory]
    [InlineData(FragmentPiece.None)]
    [InlineData(FragmentPiece.Continuation)]
    [InlineData(FragmentPiece.LastPiece)]
    public void should_map_all_six_arguments_without_swapping_offsets(FragmentPiece piece)
    {
        var route = new object();
        var slice = new PlannedSlice<object>(3, route, 11, 500, 412, piece);

        Assert.Equal(3, slice.Outbox);
        Assert.Same(route, slice.Route);
        Assert.Equal(11, slice.Start);
        Assert.Equal(500, slice.End);
        Assert.Equal(412, slice.LastFrameStart);
        Assert.Equal(piece, slice.Piece);
    }

    [Fact]
    public void should_default_to_zero_fields_and_no_piece()
    {
        var slice = default(PlannedSlice<string>);

        Assert.Equal(0, slice.Outbox);
        Assert.Null(slice.Route);
        Assert.Equal(0, slice.Start);
        Assert.Equal(0, slice.End);
        Assert.Equal(0, slice.LastFrameStart);
        Assert.Equal(FragmentPiece.None, slice.Piece);
    }

    [Fact]
    public void should_support_value_type_routes_and_boundary_offsets()
    {
        var slice = new PlannedSlice<uint>(
            int.MaxValue,
            uint.MaxValue,
            0,
            int.MaxValue,
            int.MaxValue,
            FragmentPiece.LastPiece
        );

        Assert.Equal(int.MaxValue, slice.Outbox);
        Assert.Equal(uint.MaxValue, slice.Route);
        Assert.Equal(0, slice.Start);
        Assert.Equal(int.MaxValue, slice.End);
        Assert.Equal(int.MaxValue, slice.LastFrameStart);
        Assert.Equal(FragmentPiece.LastPiece, slice.Piece);
    }
}
