using Typeport.Duplex.IO.Http;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Core.Envelope;

namespace Typeport.Duplex.Tests;

public sealed class SequenceReaderBoundaryTests
{
    [Theory]
    [InlineData(0)]
    [InlineData(-1)]
    [InlineData(Records.MaxLength + 1)]
    public void should_reject_out_of_range_sequence_limit(int limit)
    {
        var error = Assert.Throws<ArgumentOutOfRangeException>(() =>
            new SequenceReader(limit, allowHeartbeat: false)
        );

        Assert.Equal("limit", error.ParamName);
    }

    [Fact]
    public void should_finish_cleanly_on_fresh_or_heartbeat_only_input()
    {
        var fresh = new SequenceReader(16, allowHeartbeat: true);
        fresh.Finish();

        var beats = new SequenceReader(16, allowHeartbeat: true);
        Assert.Empty(beats.Read(new byte[] { 0, 0, 0 }, 3).ToArray());
        beats.Finish();
    }

    [Fact]
    public void should_throw_on_heartbeat_when_heartbeats_disallowed()
    {
        var reader = new SequenceReader(16, allowHeartbeat: false);

        var error = Assert.Throws<InvalidDataException>(() =>
            reader.Read(new byte[] { 0 }, 1).ToArray()
        );

        Assert.Equal("Invalid sequence", error.Message);
        Assert.IsType<DecodeException>(error.InnerException);
    }

    [Fact]
    public void should_ignore_bytes_past_count()
    {
        var record = Records.Encode(new byte[] { 1, 2, 3 }, 5);
        var chunk = new byte[record.Length + 5];
        Array.Fill(chunk, (byte)0xff);
        Array.Copy(record, chunk, record.Length);
        var reader = new SequenceReader(16, allowHeartbeat: false);

        var item = Assert.Single(reader.Read(chunk, record.Length));
        reader.Finish();

        Assert.Equal(5UL, item.Sequence);
        Assert.Equal(new byte[] { 1, 2, 3 }, item.Batch);
    }

    [Fact]
    public void should_throw_truncated_when_record_body_is_partial()
    {
        var reader = new SequenceReader(16, allowHeartbeat: false);

        Assert.Empty(reader.Read(new byte[] { 5, 1 }, 2).ToArray());
        var error = Assert.Throws<InvalidDataException>(() => reader.Finish());

        Assert.Equal("Truncated binary record", error.Message);
        Assert.Null(error.InnerException);
    }

    [Fact]
    public void should_wrap_record_over_reader_limit_as_invalid_envelope()
    {
        var reader = new SequenceReader(2, allowHeartbeat: false);
        var input = Records.Encode(new byte[] { 1, 2, 3 }, 1);

        var error = Assert.Throws<InvalidDataException>(() =>
            reader.Read(input, input.Length).ToArray()
        );

        Assert.Equal("Invalid binary envelope", error.Message);
        Assert.IsType<StreamException>(error.InnerException);
    }
}
