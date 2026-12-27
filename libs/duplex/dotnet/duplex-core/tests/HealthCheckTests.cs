namespace Typeport.Duplex.Tests;

public sealed class HealthCheckTests
{
    [Fact]
    public void should_expose_fixed_default_thresholds_on_shared_instance()
    {
        Assert.Same(HealthCheck.Default, HealthCheck.Default);
        Assert.Equal(5000u, HealthCheck.Default.Interval);
        Assert.Equal(2u, HealthCheck.Default.UnhealthyThreshold);
        Assert.Equal(3u, HealthCheck.Default.CloseThreshold);
    }

    [Fact]
    public void should_apply_null_overrides_by_retaining_current_values()
    {
        var health = new HealthCheck(100, 2, 5);

        var copy = health.ApplyOverrides(null, null, null);

        Assert.NotSame(health, copy);
        Assert.Equal(100u, copy.Interval);
        Assert.Equal(2u, copy.UnhealthyThreshold);
        Assert.Equal(5u, copy.CloseThreshold);
    }

    [Fact]
    public void should_apply_only_non_null_overrides_and_preserve_original()
    {
        var health = new HealthCheck(100, 2, 5);

        var copy = health.ApplyOverrides(null, 4, null);

        Assert.Equal(100u, copy.Interval);
        Assert.Equal(4u, copy.UnhealthyThreshold);
        Assert.Equal(5u, copy.CloseThreshold);
        Assert.Equal(100u, health.Interval);
        Assert.Equal(2u, health.UnhealthyThreshold);
        Assert.Equal(5u, health.CloseThreshold);
    }

    [Theory]
    [InlineData(0u, 0u, 0u)]
    [InlineData(uint.MaxValue, uint.MaxValue, uint.MaxValue)]
    public void should_treat_zero_and_max_uint_overrides_as_values(
        uint interval,
        uint unhealthy,
        uint close
    )
    {
        var health = HealthCheck.Default;

        var copy = health.ApplyOverrides(interval, unhealthy, close);

        Assert.Equal(interval, copy.Interval);
        Assert.Equal(unhealthy, copy.UnhealthyThreshold);
        Assert.Equal(close, copy.CloseThreshold);
        Assert.Equal(5000u, health.Interval);
    }
}
