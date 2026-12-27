using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Tests;

public sealed class HeaderBoundaryTests
{
    [Fact]
    public void should_expose_transport_header_names()
    {
        Assert.Equal("duplex-transport", Headers.Transport);
        Assert.Equal("duplex-received", Headers.Received);
    }

    [Fact]
    public void should_create_16_byte_random_values()
    {
        Assert.Equal(16, Headers.CreateRandomBytes().Length);
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]
    [InlineData("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]
    [InlineData("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaag")]
    [InlineData("gaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]
    public void should_reject_ids_with_wrong_length_or_non_hex_at_boundary(string? value)
    {
        Assert.Null(Headers.ParseId(value));
    }

    [Fact]
    public void should_lower_case_a_32_character_hex_id()
    {
        var upper = new string('A', 32);

        Assert.Equal(new string('a', 32), Headers.ParseId(upper));
    }

    [Fact]
    public void should_parse_zero_cursor_as_value_not_null()
    {
        Assert.Equal((ulong?)0UL, Headers.ParseCursor("0"));
        Assert.Equal((ulong?)0UL, Headers.ParseCursor("  +000 "));
    }

    [Theory]
    [InlineData("")]
    [InlineData("   ")]
    [InlineData("4 2")]
    [InlineData("++1")]
    [InlineData("+ 1")]
    [InlineData("1+")]
    [InlineData("0x10")]
    public void should_reject_cursors_with_inner_or_invalid_characters(string value)
    {
        Assert.Null(Headers.ParseCursor(value));
    }

    [Theory]
    [InlineData("\t42\n", 42UL)]
    [InlineData(" 1 ", 1UL)]
    [InlineData(" +42 ", 42UL)]
    public void should_trim_surrounding_whitespace_on_cursor(string value, ulong number)
    {
        Assert.Equal((ulong?)number, Headers.ParseCursor(value));
    }

    [Fact]
    public void should_parse_one_below_max_cursor_without_overflow()
    {
        Assert.Equal(ulong.MaxValue - 1UL, Headers.ParseCursor("18446744073709551614"));
    }
}
