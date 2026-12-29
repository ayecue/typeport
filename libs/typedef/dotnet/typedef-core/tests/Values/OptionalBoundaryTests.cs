using System.Text;
using Typeport.Typedef.Core.Values;

namespace Typeport.Typedef.Core.Tests.Values;

public sealed class OptionalBoundaryTests
{
    [Fact]
    public void should_mark_null_reference_value_present_distinctly_from_absent()
    {
        Optional<string?> present = new Optional<string?>(null);
        Optional<string?> absent = default;

        Assert.True(present.HasValue);
        Assert.Null(present.Value);
        Assert.Equal("null", present.ToString());
        Assert.False(absent.HasValue);
        Assert.Equal("absent", absent.ToString());
    }

    [Fact]
    public void should_mark_implicit_null_conversion_as_present()
    {
        Optional<string?> value = (string?)null;

        Assert.True(value.HasValue);
        Assert.Null(value.Value);
        Assert.Equal("null", value.ToString());
    }

    [Fact]
    public void should_throw_with_message_when_reading_value_of_absent_optional()
    {
        var absent = default(Optional<int>);

        var error = Assert.Throws<InvalidOperationException>(() => _ = absent.Value);

        Assert.Equal("the optional field is absent", error.Message);
    }

    [Fact]
    public void should_delegate_to_string_to_present_value_to_string()
    {
        var present = new Optional<StringBuilder>(new StringBuilder("payload"));
        Optional<long> implicitValue = 99L;

        Assert.Equal("payload", present.ToString());
        Assert.True(implicitValue.HasValue);
        Assert.Equal(99L, implicitValue.Value);
        Assert.Equal("99", implicitValue.ToString());
    }
}
