namespace Typeport.Duplex.Strategy.Tests;

public sealed class EnumValuesTests
{
    [Fact]
    public void should_assign_fixed_values_to_selection_members()
    {
        Assert.Equal(0, (int)Selection.Accepted);
        Assert.Equal(1, (int)Selection.Blocked);
        Assert.Equal(2, (int)Selection.Full);
        Assert.Equal(3, Enum.GetValues<Selection>().Length);
    }

    [Fact]
    public void should_assign_fixed_values_to_delivery_status_members()
    {
        Assert.Equal(0, (int)DeliveryStatus.Stored);
        Assert.Equal(1, (int)DeliveryStatus.Replaced);
        Assert.Equal(2, Enum.GetValues<DeliveryStatus>().Length);
    }

    [Fact]
    public void should_assign_fixed_values_to_pending_encoding_members()
    {
        Assert.Equal(0, (int)PendingEncoding.Unavailable);
        Assert.Equal(1, (int)PendingEncoding.Copy);
        Assert.Equal(2, (int)PendingEncoding.Encode);
        Assert.Equal(3, Enum.GetValues<PendingEncoding>().Length);
    }

    [Fact]
    public void should_assign_fixed_values_to_fragment_piece_members()
    {
        Assert.Equal(0, (int)FragmentPiece.None);
        Assert.Equal(1, (int)FragmentPiece.Continuation);
        Assert.Equal(2, (int)FragmentPiece.LastPiece);
        Assert.Equal(3, Enum.GetValues<FragmentPiece>().Length);
    }
}
