using ModelVersion = Typeport.Duplex.Version;

namespace Typeport.Duplex.Tests;

public sealed class VersionNumberTests
{
    [Fact]
    public void should_default_to_zero_major_and_minor()
    {
        var version = default(VersionNumber);

        Assert.Equal(0, version.Major);
        Assert.Equal(0, version.Minor);
        Assert.Equal("0.0", version.ToString());
    }

    [Theory]
    [InlineData((ushort)0, (ushort)0)]
    [InlineData((ushort)65535, (ushort)65535)]
    [InlineData((ushort)3, (ushort)17)]
    public void should_convert_to_and_from_model_version(ushort major, ushort minor)
    {
        var version = new VersionNumber(major, minor);

        ModelVersion model = version.ToVersion();

        Assert.Equal(major, model.Major);
        Assert.Equal(minor, model.Minor);
        Assert.Equal(version, VersionNumber.CreateFromVersion(model));
        Assert.Equal($"{major}.{minor}", version.ToString());
    }

    [Fact]
    public void should_lower_only_minor_in_select_lower_minor()
    {
        var current = new VersionNumber(2, 5);

        Assert.Equal(new VersionNumber(2, 3), current.SelectLowerMinor(new VersionNumber(1, 3)));
        Assert.Equal(new VersionNumber(2, 5), current.SelectLowerMinor(new VersionNumber(9, 8)));
        Assert.Equal(new VersionNumber(2, 5), current.SelectLowerMinor(new VersionNumber(2, 5)));
        Assert.Equal(new VersionNumber(2, 0), current.SelectLowerMinor(new VersionNumber(2, 0)));
    }

    [Fact]
    public void should_compare_values_across_equatable_and_object_overloads()
    {
        var version = new VersionNumber(1, 2);
        var equal = new VersionNumber(1, 2);

        Assert.True(version.Equals(equal));
        Assert.True(version.Equals((object)equal));
        Assert.False(version.Equals((object?)null));
        Assert.False(version.Equals("1.2"));
        Assert.Equal(version.GetHashCode(), equal.GetHashCode());
    }

    [Fact]
    public void should_compare_both_version_components()
    {
        var version = new VersionNumber(1, 2);

        Assert.NotEqual(version, new VersionNumber(2, 2));
        Assert.NotEqual(version, new VersionNumber(1, 3));
        Assert.NotEqual(version, new VersionNumber(2, 1));
    }
}
