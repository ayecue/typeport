namespace Typeport.Duplex.Strategy.Tests;

public sealed class SendDescriptionTests
{
    [Fact]
    public void should_assign_each_constructor_argument_to_its_property()
    {
        var description = new SendDescription(17u, true, 4096L);

        Assert.Equal(17u, description.MessageId);
        Assert.True(description.IsPrompt);
        Assert.Equal(4096L, description.BodyLimit);
    }

    [Fact]
    public void should_default_body_limit_to_zero_rather_than_unbounded()
    {
        var description = default(SendDescription);

        Assert.Equal(0u, description.MessageId);
        Assert.False(description.IsPrompt);
        Assert.Equal(0L, description.BodyLimit);
    }

    [Theory]
    [InlineData(0L)]
    [InlineData(1L)]
    [InlineData(long.MaxValue)]
    public void should_preserve_body_limit_boundaries(long bodyLimit)
    {
        var description = new SendDescription(uint.MaxValue, false, bodyLimit);

        Assert.Equal(uint.MaxValue, description.MessageId);
        Assert.False(description.IsPrompt);
        Assert.Equal(bodyLimit, description.BodyLimit);
    }
}
