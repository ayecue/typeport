using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Json.Envelope;
using Typeport.Typecast.Stream.Read;
using Typeport.Typecast.Stream.Tests.Support;
using static Typeport.Typecast.Stream.Tests.Support.RecordBufferFixture;
using static Typeport.Typecast.Stream.Tests.Support.RecordStreamFixture;

namespace Typeport.Typecast.Stream.Tests.Read;

public class RecordBufferTests
{
    [Fact]
    public void should_limit_the_buffer_to_one_record_and_one_read()
    {
        var envelope = new BufferTracingEnvelope(LengthEnvelope.Instance);
        var stream = new RecordStream(envelope, MaxRecordBytes);
        var records = ReadAll(stream, EncloseAll(new byte[MaxRecordBytes]));

        Assert.Equal(MaxRecordBytes, Assert.Single(records).Length);
        Assert.InRange(
            envelope.BufferSizes.Max(),
            MaxRecordBytes,
            MaxRecordBytes + LengthEnvelope.Instance.MaxHeaderBytes + ReadBytes
        );
    }

    [Fact]
    public void should_release_the_buffer_of_a_long_record_before_the_next_record()
    {
        var envelope = new BufferTracingEnvelope(LengthEnvelope.Instance);
        var stream = new RecordStream(envelope, MaxRecordBytes);
        var records = ReadAll(stream, EncloseAll(new byte[MaxRecordBytes], [1, 2], [3]));

        Assert.Equal([MaxRecordBytes, 2, 1], records.Select(record => record.Length));
        Assert.Equal([1, 2], records[1]);
        Assert.Equal([3], records[2]);
        Assert.InRange(envelope.BufferSizes[^2], 1, MaxRetainedBytes);
    }

    [Fact]
    public void should_release_the_buffer_of_an_oversized_record()
    {
        var lines = new BufferTracingEnvelope(NewlineEnvelope.Instance);
        var stream = new RecordStream(lines, MaxRecordBytes);
        Assert.Empty(ReadRecords(stream, new byte[MaxRecordBytes]));

        Assert.Throws<StreamException>(() => ReadRecords(stream, [1]));

        Assert.Equal([7], Assert.Single(ReadRecords(stream, [7, 10])));
        Assert.InRange(lines.BufferSizes[^1], 1, MaxRetainedBytes);
    }

    [Fact]
    public void should_reuse_the_buffer_of_repeated_records_up_to_the_retained_size()
    {
        var envelope = new BufferTracingEnvelope(LengthEnvelope.Instance);
        var stream = new RecordStream(envelope, MaxRecordBytes);
        ReadAll(stream, EncloseAll(new byte[200_000]));
        var size = envelope.BufferSizes[^1];

        ReadAll(stream, EncloseAll(new byte[200_000]));

        Assert.InRange(size, 200_000, MaxRetainedBytes);
        Assert.Equal(size, envelope.BufferSizes[^1]);
    }
}
