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

    [Fact]
    public void should_preserve_fifo_order_during_reentrant_processing()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        var received = new List<byte>();
        var firstBatch = EncloseAll([21], [42]);
        var nestedBatch = EncloseAll([63]);

        stream.Process(
            firstBatch,
            firstBatch.Length,
            record =>
            {
                received.Add(record[0]);
                if (record[0] == 21)
                    stream.Process(
                        nestedBatch,
                        nestedBatch.Length,
                        nested => received.Add(nested[0])
                    );
            }
        );

        Assert.Equal([21, 42, 63], received);
        Assert.Equal(0, stream.UnreadBytes);
    }

    [Fact]
    public void should_not_mask_a_receiver_exception_with_a_malformed_trailing_header()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        var expected = new InvalidOperationException("callback failed");
        byte[] input = [.. EncloseAll([1]), 0x80, 0x80, 0x80, 0x80, 0x01];

        var actual = Assert.Throws<InvalidOperationException>(() =>
            stream.Process(input, input.Length, _ => throw expected)
        );

        Assert.Same(expected, actual);
        Assert.Throws<StreamException>(() => ReadRecords(stream, []));
    }

    [Theory]
    [InlineData(false, 0)]
    [InlineData(false, 65_535)]
    [InlineData(false, 65_536)]
    [InlineData(true, 0)]
    [InlineData(true, 65_535)]
    [InlineData(true, 65_536)]
    public void should_reset_after_a_trailing_framing_error_regardless_of_next_chunk_size(
        bool split,
        int nextLength
    )
    {
        var stream = new RecordStream(LengthEnvelope.Instance, 8);
        var failure = new InvalidOperationException("receiver failed");

        var actual = Assert.Throws<InvalidOperationException>(() =>
        {
            if (split)
            {
                stream.Process([1], 1, _ => throw new Exception("incomplete record"));
                stream.Process([21, 9], 2, _ => throw failure);
            }
            else
            {
                stream.Process([1, 21, 9], 3, _ => throw failure);
            }
        });

        Assert.Same(failure, actual);
        var next = new byte[nextLength];
        Assert.Throws<StreamException>(() =>
            stream.Process(next, next.Length, _ => throw new Exception("extra record"))
        );
        Assert.Equal(0, stream.UnreadBytes);
        Assert.Equal(
            [
                [42],
            ],
            ReadRecords(stream, [1, 42])
        );
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_isolate_remaining_records_when_the_receiver_reuses_the_input_array(
        bool split
    )
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        byte[] buffer = split ? [21, 1, 42] : [1, 21, 1, 42];
        if (split)
            stream.Process([1], 1, _ => throw new Exception("incomplete record"));
        var delivered = new List<byte>();

        void Receive(byte[] data)
        {
            delivered.Add(data.Single());
            if (data[0] != 21)
                return;
            buffer[^1] = 77;
            buffer[0] = 1;
            buffer[1] = 63;
            stream.Process(buffer, 2, Receive);
        }

        stream.Process(buffer, buffer.Length, Receive);

        Assert.Equal([21, 42, 63], delivered);
        Assert.Equal(0, stream.UnreadBytes);
    }

    [Fact]
    public void should_not_preallocate_a_large_buffer_from_a_header_alone()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        var header = LengthEnvelope.Instance.CreateHeader(4 * 1024 * 1024);

        stream.Process(header, header.Length, _ => throw new Exception("incomplete"));

        var internalBuffer = (byte[])
            typeof(RecordStream)
                .GetField(
                    "buffer",
                    System.Reflection.BindingFlags.NonPublic
                        | System.Reflection.BindingFlags.Instance
                )!
                .GetValue(stream)!;

        Assert.Equal(header.Length, stream.UnreadBytes);
        Assert.True(
            internalBuffer.Length <= 64 * 1024,
            $"expected <= 65536 bytes for header-only read, got {internalBuffer.Length}"
        );

        // Split header must also stay bounded.
        var splitStream = new RecordStream(LengthEnvelope.Instance);
        splitStream.Process(header[..2], 2, _ => throw new Exception("incomplete"));
        splitStream.Process(header[2..], header.Length - 2, _ => throw new Exception("incomplete"));

        var splitBuffer = (byte[])
            typeof(RecordStream)
                .GetField(
                    "buffer",
                    System.Reflection.BindingFlags.NonPublic
                        | System.Reflection.BindingFlags.Instance
                )!
                .GetValue(splitStream)!;

        Assert.Equal(header.Length, splitStream.UnreadBytes);
        Assert.True(
            splitBuffer.Length <= 64 * 1024,
            $"expected <= 65536 bytes for split header, got {splitBuffer.Length}"
        );
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_reset_cleanly_after_quota_refusal_followed_by_a_framing_error(bool split)
    {
        var stream = new RecordStream(LengthEnvelope.Instance, 8);
        var quota = new TestQuota(0);

        if (split)
        {
            Assert.True(stream.Process([1], 1, _ => throw new Exception("incomplete"), quota));
            Assert.False(stream.Process([21, 9], 2, _ => throw new Exception("refused"), quota));
        }
        else
        {
            Assert.False(stream.Process([1, 21, 9], 3, _ => throw new Exception("refused"), quota));
        }

        quota.Allow(1);
        var received = new List<byte>();
        var next = new byte[65_536];
        Assert.Throws<StreamException>(() =>
            stream.Process(next, next.Length, record => received.Add(record[0]), quota)
        );
        Assert.Equal([21], received);
        Assert.Equal(0, stream.UnreadBytes);
        Assert.Equal(
            [
                [42],
            ],
            ReadRecords(stream, [1, 42])
        );
    }

    private sealed class TestQuota(int budget) : IRecordQuota
    {
        private int budget = budget;

        public void Allow(int count) => budget += count;

        public bool TryReserve(int length)
        {
            if (budget <= 0)
                return false;
            budget--;
            return true;
        }

        public void Release(int length) => budget++;
    }
}
