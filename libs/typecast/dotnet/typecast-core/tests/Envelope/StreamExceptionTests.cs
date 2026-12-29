using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Core.Tests.Envelope;

public class StreamExceptionTests
{
    [Fact]
    public void should_name_the_limit_a_record_broke()
    {
        var error = StreamException.CreateRecordSize(300, 200);

        Assert.Equal("a record of 300 bytes is longer than 200", error.Message);
    }
}
