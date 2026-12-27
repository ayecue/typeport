using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Binary.Tests;

public class LengthEnvelopeTests
{
    [Fact]
    public void should_create_headers_and_find_complete_records()
    {
        var envelope = LengthEnvelope.Instance;
        Assert.Equal(4, envelope.MaxHeaderBytes);
        Assert.Equal((1 << 28) - 1, envelope.MaxRecordBytes);
        Assert.Empty(envelope.Footer);

        var header = envelope.CreateHeader(3);
        Assert.Equal(new byte[] { 3 }, header);

        byte[] framed = [3, 10, 20, 30, 99];
        var span = envelope.FindRecord(framed, 0, framed.Length, 16);
        Assert.NotNull(span);
        Assert.Equal((1, 4, 4), (span.Value.Start, span.Value.End, span.Value.Next));

        // Incomplete payload returns null
        Assert.Null(envelope.FindRecord(framed, 0, 3, 16));
        // Incomplete multi-byte header returns null
        Assert.Null(envelope.FindRecord([0x80, 0x80], 0, 2, 1024));
    }

    [Fact]
    public void should_reject_invalid_header_lengths_oversized_records_and_wide_headers()
    {
        var envelope = LengthEnvelope.Instance;

        Assert.Throws<ArgumentOutOfRangeException>(() => envelope.CreateHeader(-1));
        Assert.Throws<ArgumentOutOfRangeException>(() =>
            envelope.CreateHeader(envelope.MaxRecordBytes + 1)
        );

        var writer = new BinaryWriter();
        envelope.WriteHeader(writer, 200);
        writer.WriteRaw(new byte[200]);
        var bytes = writer.ToArray();

        var span = envelope.FindRecord(bytes, 0, bytes.Length, 200);
        Assert.NotNull(span);
        Assert.Equal(202, span.Value.Next);

        Assert.Throws<StreamException>(() => envelope.FindRecord(bytes, 0, bytes.Length, 199));
        Assert.Throws<StreamException>(() =>
            envelope.FindRecord([0x80, 0x80, 0x80, 0x80, 0x01], 0, 5, 1024)
        );
    }
}
