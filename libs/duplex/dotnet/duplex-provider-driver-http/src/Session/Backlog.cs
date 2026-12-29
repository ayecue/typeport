#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Internal.Provider.Driver.Http;

internal sealed class Backlog
{
    private readonly int limit;
    private readonly Dictionary<ulong, byte[]> records = new();
    private int retainedBytes;
    private ulong lastHandoff;

    internal Backlog(int limit) => this.limit = limit;

    internal int PendingHandoffBytes { get; private set; }
    internal ulong Last { get; private set; }
    internal ulong Ackd { get; private set; }
    internal RecordCapacity Capacity =>
        Last == ulong.MaxValue
            ? default
            : new RecordCapacity(
                Records.GetCapacity(limit - retainedBytes, Last + 1),
                Records.GetCapacity(limit, Last + 1)
            );

    internal bool TryAppend(byte[] batch)
    {
        if (batch.Length == 0 || batch.Length > Capacity.Available)
            return false;
        var record = Records.Encode(batch, Last + 1);
        records.Add(++Last, record);
        retainedBytes += record.Length;
        PendingHandoffBytes += record.Length;
        return true;
    }

    internal bool Ack(ulong sequence)
    {
        if (sequence <= Ackd)
            return false;
        while (Ackd < sequence)
        {
            var record = records[++Ackd];
            records.Remove(Ackd);
            retainedBytes -= record.Length;
            if (Ackd > lastHandoff)
                PendingHandoffBytes -= record.Length;
        }
        lastHandoff = Math.Max(lastHandoff, sequence);
        return true;
    }

    internal bool HandOff(ulong sequence)
    {
        if (sequence <= lastHandoff)
            return false;
        if (sequence == Last)
            PendingHandoffBytes = 0;
        else
        {
            while (lastHandoff < sequence)
                PendingHandoffBytes -= records[++lastHandoff].Length;
        }
        lastHandoff = sequence;
        return true;
    }

    internal byte[][] Collect(ulong cursor)
    {
        if (cursor >= Last || records.Count == 0)
            return Array.Empty<byte[]>();
        var index = Math.Max(cursor, Ackd);
        var result = new byte[(int)(Last - index)][];
        for (var i = 0; i < result.Length; i++)
            result[i] = records[++index];
        return result;
    }

    internal void Clear()
    {
        records.Clear();
        PendingHandoffBytes = retainedBytes = 0;
        Ackd = lastHandoff = Last;
    }
}
