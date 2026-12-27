namespace Typeport.Duplex.Diagnostics.Events.Tests;

public sealed class LogOptionsTests
{
    [Fact]
    public void should_default_to_warning_minimum_and_64_capacity()
    {
        var options = new LogOptions();

        Assert.Equal(LogSeverity.Warning, options.Minimum);
        Assert.Equal(64, options.Capacity);
        Assert.Equal(64, LogOptions.DefaultCapacity);
        Assert.Equal(1024, LogOptions.MaxCapacity);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(64)]
    [InlineData(1024)]
    public void should_accept_capacity_boundaries(int capacity)
    {
        var options = new LogOptions(LogSeverity.Information, capacity);

        Assert.Equal(LogSeverity.Information, options.Minimum);
        Assert.Equal(capacity, options.Capacity);
    }

    [Theory]
    [InlineData(-1)]
    [InlineData(2)]
    [InlineData(int.MaxValue)]
    public void should_reject_undefined_minimum_severity(int raw)
    {
        var error = Assert.Throws<ArgumentOutOfRangeException>(() =>
            new LogOptions((LogSeverity)raw)
        );

        Assert.Equal("minimum", error.ParamName);
    }

    [Theory]
    [InlineData(int.MinValue)]
    [InlineData(-1)]
    [InlineData(0)]
    [InlineData(1025)]
    [InlineData(int.MaxValue)]
    public void should_reject_capacity_outside_one_to_maximum(int capacity)
    {
        var error = Assert.Throws<ArgumentOutOfRangeException>(() =>
            new LogOptions(capacity: capacity)
        );

        Assert.Equal("capacity", error.ParamName);
    }
}
