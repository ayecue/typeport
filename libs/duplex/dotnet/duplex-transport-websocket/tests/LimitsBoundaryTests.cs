namespace Typeport.Duplex.IO.WebSocket.Tests;

public sealed class LimitsBoundaryTests
{
    [Fact]
    public void should_default_both_limits_to_16_mib()
    {
        var limits = new WebSocketLimits();

        Assert.Equal(16 * 1024 * 1024, WebSocketLimits.DefaultBytes);
        Assert.Equal(WebSocketLimits.DefaultBytes, limits.MaxBatchBytes);
        Assert.Equal(WebSocketLimits.DefaultBytes, limits.MaxPendingBytes);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(1024)]
    [InlineData(0x7fffffc6)]
    public void should_accept_batch_limit_inside_array_capacity_boundary(int batchBytes)
    {
        var limits = new WebSocketLimits(batchBytes, batchBytes);

        Assert.Equal(batchBytes, limits.MaxBatchBytes);
        Assert.Equal(batchBytes, limits.MaxPendingBytes);
    }

    [Theory]
    [InlineData(0x7fffffc7)]
    [InlineData(int.MaxValue)]
    public void should_reject_batch_limit_above_array_capacity(int batchBytes)
    {
        var error = Assert.Throws<ArgumentOutOfRangeException>(() =>
            new WebSocketLimits(batchBytes, 1)
        );

        Assert.Equal("maxBatchBytes", error.ParamName);
    }

    [Fact]
    public void should_allow_max_pending_bytes_above_batch_array_cap()
    {
        var limits = new WebSocketLimits(maxBatchBytes: 1, maxPendingBytes: int.MaxValue);

        Assert.Equal(1, limits.MaxBatchBytes);
        Assert.Equal(int.MaxValue, limits.MaxPendingBytes);
    }

    [Fact]
    public void should_report_pending_parameter_name_when_only_pending_limit_is_zero()
    {
        var error = Assert.Throws<ArgumentOutOfRangeException>(() =>
            new WebSocketLimits(WebSocketLimits.DefaultBytes, 0)
        );

        Assert.Equal("maxPendingBytes", error.ParamName);
    }
}
