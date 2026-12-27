using System.Text;
using Typeport.Typedef.Core.Validation;
using Typeport.Typedef.TestSupport.Support;

namespace Typeport.Typedef.Core.Tests.Validation;

public sealed class PatternTests
{
    [Fact]
    public void should_match_exact_byte_sequence_and_reject_prefix_or_suffix_extensions()
    {
        var pattern = Pattern.Decode(PatternSetup.CreateAbPatternBase64());

        Assert.True(pattern.Matches(Encoding.UTF8.GetBytes("ab"), 0, 2));
        Assert.False(pattern.Matches(Encoding.UTF8.GetBytes("aba"), 0, 3));
        Assert.False(pattern.Matches(Encoding.UTF8.GetBytes("aab"), 0, 3));
        Assert.False(pattern.Matches(Encoding.UTF8.GetBytes("a"), 0, 1));
        Assert.False(pattern.Matches(Encoding.UTF8.GetBytes("b"), 0, 1));
        Assert.False(pattern.Matches(Array.Empty<byte>(), 0, 0));
    }

    [Fact]
    public void should_respect_from_and_to_slice_bounds()
    {
        var pattern = Pattern.Decode(PatternSetup.CreateAbPatternBase64());
        var bytes = Encoding.UTF8.GetBytes("xaby");

        Assert.True(pattern.Matches(bytes, 1, 3));
        Assert.False(pattern.Matches(bytes, 0, 3));
        Assert.False(pattern.Matches(bytes, 1, 4));
    }

    [Fact]
    public void should_reject_owner_mismatch_and_dead_state_transitions()
    {
        var pattern = Pattern.Decode(PatternSetup.CreateAbPatternBase64());

        Assert.True(pattern.Matches(Encoding.UTF8.GetBytes("ab"), 0, 2));
        Assert.False(pattern.Matches(Encoding.UTF8.GetBytes("aa"), 0, 2));
        Assert.False(pattern.Matches(Encoding.UTF8.GetBytes("ac"), 0, 2));
        Assert.False(pattern.Matches(Encoding.UTF8.GetBytes("axyz"), 0, 4));
    }

    [Fact]
    public void should_check_start_acceptance_on_empty_range()
    {
        var pattern = Pattern.Decode(PatternSetup.CreateSingleStatePatternBase64(1));

        Assert.True(pattern.Matches(Encoding.UTF8.GetBytes("anything"), 2, 2));
    }

    [Fact]
    public void should_reject_nonempty_input_when_transition_table_has_no_slots()
    {
        var pattern = Pattern.Decode(PatternSetup.CreateSingleStatePatternBase64(1));

        Assert.False(pattern.Matches(Encoding.UTF8.GetBytes("a"), 0, 1));
    }

    [Fact]
    public void should_require_acceptance_byte_equal_to_one()
    {
        var pattern = Pattern.Decode(PatternSetup.CreateSingleStatePatternBase64(2));

        Assert.False(pattern.Matches(Array.Empty<byte>(), 0, 0));
    }

    [Fact]
    public void should_throw_format_exception_for_invalid_base64()
    {
        Assert.Throws<FormatException>(() => Pattern.Decode("%%%"));
    }

    [Theory]
    [InlineData(0)]
    [InlineData(1)]
    [InlineData(20)]
    public void should_throw_argument_exception_for_short_header(int count)
    {
        var base64 = Convert.ToBase64String(new byte[count]);

        Assert.ThrowsAny<ArgumentException>(() => Pattern.Decode(base64));
    }

    [Fact]
    public void should_throw_argument_exception_when_trailing_acceptance_is_missing()
    {
        var complete = Convert.FromBase64String(PatternSetup.CreateSingleStatePatternBase64(1));
        var partialBase64 = Convert.ToBase64String(complete[..^1]);

        Assert.Throws<ArgumentException>(() => Pattern.Decode(partialBase64));
    }
}
