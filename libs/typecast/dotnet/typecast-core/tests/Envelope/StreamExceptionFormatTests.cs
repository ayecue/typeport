using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Core.Tests.Envelope;

public sealed class StreamExceptionFormatTests
{
    [Theory]
    [InlineData(0L, 0, "a record of 0 bytes is longer than 0")]
    [InlineData(129L, 128, "a record of 129 bytes is longer than 128")]
    [InlineData(long.MaxValue, 64, "a record of 9223372036854775807 bytes is longer than 64")]
    public void should_format_record_size_failure(long length, int maximum, string expectedText)
    {
        var error = StreamException.CreateRecordSize(length, maximum);

        Assert.Equal(expectedText, error.Message);
        Assert.Null(error.InnerException);
        Assert.IsAssignableFrom<Exception>(error);
    }

    [Theory]
    [InlineData(0, "a record header exceeds 0 bytes")]
    [InlineData(4, "a record header exceeds 4 bytes")]
    [InlineData(int.MaxValue, "a record header exceeds 2147483647 bytes")]
    public void should_format_header_size_failure(int maximum, string expectedText)
    {
        var error = StreamException.CreateHeaderSize(maximum);

        Assert.Equal(expectedText, error.Message);
        Assert.Null(error.InnerException);
    }

    [Fact]
    public void should_create_incomplete_record_failure_with_fixed_message()
    {
        var first = StreamException.CreateIncomplete();
        var second = StreamException.CreateIncomplete();

        Assert.Equal("the input ends inside a record", first.Message);
        Assert.Null(first.InnerException);
        Assert.NotSame(first, second);
    }
}
