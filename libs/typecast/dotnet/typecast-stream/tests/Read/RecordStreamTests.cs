using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Stream.Read;
using static Typeport.Typecast.Stream.Tests.Support.RecordStreamFixture;

namespace Typeport.Typecast.Stream.Tests.Read;

public class RecordStreamTests
{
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
}
