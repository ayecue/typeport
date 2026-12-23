using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Json.Envelope;
using Typeport.Typecast.Stream.Read;
using static Typeport.Typecast.Stream.Tests.Support.RecordStreamFixture;

namespace Typeport.Typecast.Stream.Tests.Read;

public class RecordStreamTests
{
    [Fact]
    public void ShouldResumeOnlyTheIncompleteLineAfterGrowingTheBuffer()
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
    public void ShouldLimitLineLengthAcrossReadsAndResetAfterOverflow()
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
    public void ShouldWriteALongRecordAfterItsLengthAsAVaruint()
    {
        Assert.Equal([0xac, 0x02], LengthEnvelope.Instance.CreateHeader(300));
    }

    [Fact]
    public void ShouldReadBackTheRecordsOfOneRead()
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
    public void ShouldWaitForTheRemainderOfARecordSplitAcrossReads()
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
    public void ShouldReadARecordLongerThanItsBuffer()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        var data = EncloseAll(Enumerable.Repeat((byte)9, 200_000).ToArray(), [8]);

        var records = data.Chunk(50_000).SelectMany(chunk => ReadRecords(stream, chunk)).ToArray();

        Assert.Equal([200_000, 1], records.Select(record => record.Length));
    }

    [Fact]
    public void ShouldRejectALengthPastTheLongestRecord()
    {
        var error = Assert.Throws<StreamException>(() =>
            ReadRecords(new RecordStream(LengthEnvelope.Instance, 100), EncloseAll(new byte[101]))
        );

        Assert.Equal("a record of 101 bytes is longer than 100", error.Message);
    }

    [Fact]
    public void ShouldRejectALengthOfMoreThanFourBytes()
    {
        var error = Assert.Throws<StreamException>(() =>
            ReadRecords(new RecordStream(LengthEnvelope.Instance), [0x80, 0x80, 0x80, 0x80, 0x01])
        );

        Assert.Equal("a record header exceeds 4 bytes", error.Message);
    }

    [Fact]
    public void ShouldDropTheBufferedBytesOfAMalformedRecord()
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
    public void ShouldRefuseAHeaderForALengthItCannotFrame()
    {
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            LengthEnvelope.Instance.CreateHeader(1 << 28)
        );
    }

    private sealed class TracingEnvelope(IResumableEnvelope inner) : IResumableEnvelope
    {
        public List<int> PrefixLengths { get; } = [];
        public int MaxHeaderBytes => inner.MaxHeaderBytes;
        public int MaxRecordBytes => inner.MaxRecordBytes;
        public byte[] Footer => inner.Footer;

        public byte[] CreateHeader(int length) => inner.CreateHeader(length);

        public RecordSpan? FindRecord(byte[] bytes, int start, int end, int maxLength) =>
            inner.FindRecord(bytes, start, end, maxLength);

        public RecordSpan? ResumeRecord(
            byte[] bytes,
            int start,
            int end,
            int maxLength,
            int previousLength
        )
        {
            PrefixLengths.Add(previousLength);
            return inner.ResumeRecord(bytes, start, end, maxLength, previousLength);
        }
    }
}
