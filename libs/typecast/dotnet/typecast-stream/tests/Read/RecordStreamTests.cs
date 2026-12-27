using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Json.Envelope;
using Typeport.Typecast.Stream.Read;
using Typeport.Typecast.Stream.Tests.Support;
using static Typeport.Typecast.Stream.Tests.Support.RecordStreamFixture;

namespace Typeport.Typecast.Stream.Tests.Read;

public class RecordStreamTests
{
    [Fact]
    public void should_resume_only_the_incomplete_line_after_growing_the_buffer()
    {
        var envelope = new TracingEnvelope(NewlineEnvelope.Instance);
        var stream = new RecordStream(envelope);
        Assert.Empty(ReadRecords(stream, [1]));
        Assert.Equal(
            [
                [1, 2],
                [],
            ],
            ReadRecords(stream, [2, 10, 10, 3])
        );
        Assert.Empty(ReadRecords(stream, new byte[70_000]));
        var records = ReadRecords(stream, [10, 4, 10]);
        Assert.Equal(70_001, records[0].Length);
        Assert.Equal(3, records[0][0]);
        Assert.Equal([4], records[1]);
        Assert.Equal([1, 1, 70_001], envelope.PrefixLengths);
    }

    [Fact]
    public void should_limit_line_length_across_reads_and_reset_after_overflow()
    {
        var stream = new RecordStream(NewlineEnvelope.Instance, 3);
        Assert.Empty(ReadRecords(stream, [1, 2, 3]));
        Assert.Equal(
            [
                [1, 2, 3],
            ],
            ReadRecords(stream, [10, 4, 5])
        );
        Assert.Throws<StreamException>(() => ReadRecords(stream, [6, 7, 10]));
        Assert.Equal(
            [
                [8],
            ],
            ReadRecords(stream, [8, 10])
        );
    }

    [Fact]
    public void should_write_a_long_record_after_its_length_as_a_varuint()
    {
        Assert.Equal([0xac, 0x02], LengthEnvelope.Instance.CreateHeader(300));
    }

    [Fact]
    public void should_read_back_the_records_of_one_read()
    {
        var records = ReadRecords(
            new RecordStream(LengthEnvelope.Instance),
            EncloseAll([1], [], [2, 2])
        );

        Assert.Equal(
            [
                [1],
                [],
                [2, 2],
            ],
            records
        );
    }

    [Fact]
    public void should_wait_for_the_remainder_of_a_record_split_across_reads()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        var data = EncloseAll([1, 2, 3], Enumerable.Repeat((byte)4, 200).ToArray());

        var reads = data.Chunk(3).Select(chunk => ReadRecords(stream, chunk)).ToArray();

        Assert.Equal(
            [
                [1, 2, 3],
            ],
            reads[1]
        );
        Assert.Equal(Enumerable.Repeat((byte)4, 200), reads.SelectMany(read => read).Last());
    }

    [Fact]
    public void should_read_a_record_longer_than_its_buffer()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        var data = EncloseAll(Enumerable.Repeat((byte)9, 200_000).ToArray(), [8]);

        var records = data.Chunk(50_000).SelectMany(chunk => ReadRecords(stream, chunk)).ToArray();

        Assert.Equal([200_000, 1], records.Select(record => record.Length));
    }

    [Fact]
    public void should_reject_a_length_past_the_longest_record()
    {
        var error = Assert.Throws<StreamException>(() =>
            ReadRecords(new RecordStream(LengthEnvelope.Instance, 100), EncloseAll(new byte[101]))
        );

        Assert.Equal("a record of 101 bytes is longer than 100", error.Message);
    }

    [Fact]
    public void should_reject_a_length_of_more_than_four_bytes()
    {
        var error = Assert.Throws<StreamException>(() =>
            ReadRecords(new RecordStream(LengthEnvelope.Instance), [0x80, 0x80, 0x80, 0x80, 0x01])
        );

        Assert.Equal("a record header exceeds 4 bytes", error.Message);
    }

    [Fact]
    public void should_drop_the_buffered_bytes_of_a_malformed_record()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);

        Assert.Throws<StreamException>(() => ReadRecords(stream, [0x80, 0x80, 0x80, 0x80, 0x01]));
        Assert.Equal(
            [
                [7],
            ],
            ReadRecords(stream, EncloseAll([7]))
        );
    }

    [Fact]
    public void should_refuse_a_header_for_a_length_it_cannot_frame()
    {
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            LengthEnvelope.Instance.CreateHeader(1 << 28)
        );
    }
}
