namespace Typeport.Duplex.Strategy.Tests;

public sealed class SendSessionTests
{
    [Fact]
    public void should_default_to_major_and_minor_zero()
    {
        var session = default(SendSession);

        Assert.Equal(0, session.Major);
        Assert.Equal(0, session.Minor);
    }

    [Theory]
    [InlineData((ushort)0, (ushort)0)]
    [InlineData((ushort)0, (ushort)65535)]
    [InlineData((ushort)65535, (ushort)0)]
    [InlineData((ushort)65535, (ushort)65535)]
    [InlineData((ushort)1, (ushort)2)]
    public void should_assign_major_and_minor_in_parameter_order(ushort major, ushort minor)
    {
        var session = new SendSession(major, minor);

        Assert.Equal(major, session.Major);
        Assert.Equal(minor, session.Minor);
    }

    [Fact]
    public void should_distinguish_swapped_major_and_minor()
    {
        var first = new SendSession(2, 7);
        var second = new SendSession(7, 2);

        Assert.NotEqual(first.Major, second.Major);
        Assert.NotEqual(first.Minor, second.Minor);
    }
}
