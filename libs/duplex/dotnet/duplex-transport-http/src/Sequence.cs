#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Stream.Read;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.IO.Http;

/// <summary>Consume each enumeration before supplying another chunk. Each yield is a read suspension point.</summary>
public sealed class SequenceReader : IRecordQuota
{
    private readonly RecordStream input;
    private readonly bool allowHeartbeat;
    private byte[]? pending;

    public SequenceReader(int limit, bool allowHeartbeat)
    {
        if (limit <= 0 || limit > Records.MaxLength)
            throw new ArgumentOutOfRangeException(nameof(limit));
        input = new RecordStream(LengthEnvelope.Instance, limit);
        this.allowHeartbeat = allowHeartbeat;
    }

    bool IRecordQuota.TryReserve(int length) => pending == null;

    void IRecordQuota.Release(int length) => pending = null;

    public IEnumerable<(ulong Sequence, byte[] Batch)> Read(byte[] chunk, int count)
    {
        bool consumed;
        do
        {
            pending = null;
            try
            {
                consumed = input.Process(chunk, count, record => pending = record, this);
            }
            catch (StreamException error)
            {
                throw new InvalidDataException("Invalid binary envelope", error);
            }
            count = 0;
            if (pending == null || (allowHeartbeat && pending.Length == 0))
                continue;
            var reader = new BinaryReader(pending);
            ulong sequence;
            try
            {
                sequence = reader.ReadVaruint();
            }
            catch (DecodeException error)
            {
                throw new InvalidDataException("Invalid sequence", error);
            }
            if (sequence == 0 || reader.UnreadLength == 0)
                throw new InvalidDataException();
            yield return (sequence, pending.AsSpan(reader.Offset).ToArray());
        } while (!consumed);
        pending = null;
    }

    public void Finish()
    {
        if (input.UnreadBytes != 0)
            throw new InvalidDataException("Truncated binary record");
    }
}
