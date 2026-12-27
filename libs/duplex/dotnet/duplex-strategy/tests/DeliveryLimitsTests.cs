namespace Typeport.Duplex.Strategy.Tests;

public sealed class DeliveryLimitsTests
{
    [Fact]
    public void should_define_the_maximum_buffered_bytes_contract()
    {
        Assert.Equal(16_777_216, DeliveryLimits.MaxBufferedBytes);
        Assert.Equal(16 * 1024 * 1024, DeliveryLimits.MaxBufferedBytes);
    }
}
