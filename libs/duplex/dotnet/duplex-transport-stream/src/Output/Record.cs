#nullable enable
using System;
using System.Threading.Tasks;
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

    /// <summary>Joins the header and a small batch into the internal buffer and returns the total length.</summary>
    public int PrepareJoined(byte[] batch)
    {
        record.Reset();
        LengthEnvelope.Instance.WriteHeader(record, batch.Length);
        record.WriteRaw(batch);
        return record.Size;
    }

    public byte[] Buffer => record.Buffer;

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

    public async ValueTask WriteAsync(System.IO.Stream stream, byte[] batch)
    {
        if (batch.Length > MaxJoinedBatchBytes)
        {
#if NET8_0_OR_GREATER
            await stream.WriteAsync(record.Buffer.AsMemory(0, record.Size)).ConfigureAwait(false);
            await stream.WriteAsync(batch.AsMemory()).ConfigureAwait(false);
#else
            await stream.WriteAsync(record.Buffer, 0, record.Size).ConfigureAwait(false);
            await stream.WriteAsync(batch, 0, batch.Length).ConfigureAwait(false);
#endif
            return;
        }
        record.WriteRaw(batch);
#if NET8_0_OR_GREATER
        await stream.WriteAsync(record.Buffer.AsMemory(0, record.Size)).ConfigureAwait(false);
#else
        await stream.WriteAsync(record.Buffer, 0, record.Size).ConfigureAwait(false);
#endif
    }
}
