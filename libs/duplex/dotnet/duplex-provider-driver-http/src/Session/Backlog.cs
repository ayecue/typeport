#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Internal.Provider.Driver.Http;

internal sealed class Backlog
{
    private readonly int limit;
    private readonly Dictionary<ulong, byte[]> records = new();
    private int retained;
    private ulong handed;

    internal Backlog(int limit) => this.limit = limit;

    internal int Outstanding { get; private set; }
    internal ulong Last { get; private set; }
    internal ulong Acknowledged { get; private set; }
    internal RecordCapacity Capacity =>
        Last == ulong.MaxValue
            ? default
            : new RecordCapacity(
                Records.GetCapacity(limit - retained, Last + 1),
                Records.GetCapacity(limit, Last + 1)
            );

    internal bool TryAppend(byte[] batch)
    {
        if (batch.Length == 0 || batch.Length > Capacity.Available)
            return false;
        var record = Records.Encode(batch, Last + 1);
        records.Add(++Last, record);
        retained += record.Length;
        Outstanding += record.Length;
        return true;
    }

    internal bool Acknowledge(ulong sequence)
    {
        if (sequence <= Acknowledged)
            return false;
        while (Acknowledged < sequence)
        {
            var record = records[++Acknowledged];
            records.Remove(Acknowledged);
            retained -= record.Length;
            if (Acknowledged > handed)
                Outstanding -= record.Length;
        }
        handed = Math.Max(handed, sequence);
        return true;
    }

    internal bool HandOff(ulong sequence)
    {
        if (sequence <= handed)
            return false;
        if (sequence == Last)
            Outstanding = 0;
        else
        {
            while (handed < sequence)
                Outstanding -= records[++handed].Length;
        }
        handed = sequence;
        return true;
    }

    internal byte[][] Collect(ulong cursor)
    {
        if (cursor >= Last || records.Count == 0)
            return Array.Empty<byte[]>();
        var index = Math.Max(cursor, Acknowledged);
        var result = new byte[(int)(Last - index)][];
        for (var i = 0; i < result.Length; i++)
            result[i] = records[++index];
        return result;
    }

    internal void Clear()
    {
        records.Clear();
        Outstanding = retained = 0;
        Acknowledged = handed = Last;
    }
}
