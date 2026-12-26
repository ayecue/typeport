#nullable enable
using Typeport.Typecast.Binary.Envelope;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.IO.Stream;

/// <summary>Frames one batch at a time with its length, in a reused buffer.</summary>
internal sealed class OutputRecord
{
    /// <summary>Up to this size, copying a batch costs less than a separate write for its header.</summary>
    private const int MaxJoinedBatchBytes = 16 * 1024;

    private readonly BinaryWriter record = new();

    /// <summary>Returns the size of the header.</summary>
    public int Begin(int length)
    {
        record.Reset();
        LengthEnvelope.Instance.WriteHeader(record, length);
        return record.Size;
    }

    public void Write(System.IO.Stream stream, byte[] batch)
    {
        if (batch.Length > MaxJoinedBatchBytes)
        {
            stream.Write(record.Buffer, 0, record.Size);
            stream.Write(batch, 0, batch.Length);
            return;
        }
        record.WriteRaw(batch);
        stream.Write(record.Buffer, 0, record.Size);
    }
}
