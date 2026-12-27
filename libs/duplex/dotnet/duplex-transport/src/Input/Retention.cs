#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Internal.Network;

/// <summary>Charges each backing array once, even when actions or other records separate its frames.</summary>
internal sealed class InputRetention
{
    private const int MaxSharedBytes = ReadPressure.ResumeBelowBytes;
    private readonly List<DispatchEntry> entries = new();
    private readonly Dictionary<byte[], Record> records = new();
    private readonly HashSet<byte[]> sparse = new();
    private int head;
    private long chargedEnd;
    private long chargedBytes;
    private long unchargedBytes;

    private struct Record
    {
        public int Count;
        public long Length;
        public long Last;
        public int BufferLength;
    }

    /// <summary>
    /// Exact from <see cref="MaxSharedBytes"/>. Below, it can count a record again for each run of its frames, so
    /// messages that are dispatched without waiting never enter the table.
    /// </summary>
    public long Bytes
    {
        get
        {
            if (chargedBytes + unchargedBytes >= MaxSharedBytes)
                Charge();
            return chargedBytes + unchargedBytes;
        }
    }

    public long Position { get; private set; }
    public int Count => entries.Count - head;

    public DispatchEntry Peek() => entries[head];

    public void Enqueue(DispatchEntry entry)
    {
        var buffer = entry.Body.Array;
        // A charge can end before this message is dequeued, so only an uncharged neighbor covers it.
        var isCovered =
            Position + Count > chargedEnd && Count > 0 && entries[^1].Body.Array == buffer;
        if (buffer != null && !isCovered)
            unchargedBytes += entry.BufferLength;
        entries.Add(entry);
    }

    public DispatchEntry Dequeue()
    {
        var entry = entries[head];
        entries[head++] = default;
        if (Position++ < chargedEnd)
            Release(entry);
        if (Count == 0)
            unchargedBytes = 0;
        if (head >= Count)
        {
            entries.RemoveRange(0, head);
            head = 0;
        }
        return entry;
    }

    private void Charge()
    {
        byte[]? buffer = null;
        Record record = default;
        var first = Math.Max(chargedEnd, Position);
        chargedEnd = Position + Count;
        unchargedBytes = 0;
        for (var position = first; position < chargedEnd; position++)
        {
            var entry = entries[head + (int)(position - Position)];
            var source = entry.Body.Array;
            if (source == null)
                continue;
            if (entry.HasExclusiveBody)
            {
                chargedBytes += entry.BufferLength;
                continue;
            }
            if (source != buffer)
            {
                if (buffer != null)
                    UpdateBufferRecord(buffer, record);
                buffer = source;
                if (!records.TryGetValue(buffer, out record))
                {
                    record.BufferLength = entry.BufferLength;
                    chargedBytes += record.BufferLength;
                }
            }
            record.Count++;
            record.Last = position;
            record.Length += entry.Body.Count;
        }
        if (buffer != null)
            UpdateBufferRecord(buffer, record);
    }

    private void Release(DispatchEntry entry)
    {
        var buffer = entry.Body.Array;
        if (buffer == null)
            return;
        if (entry.HasExclusiveBody)
        {
            chargedBytes -= entry.BufferLength;
            return;
        }
        var record = records[buffer];
        if (--record.Count == 0)
        {
            chargedBytes -= record.BufferLength;
            records.Remove(buffer);
            sparse.Remove(buffer);
        }
        else
        {
            record.Length -= entry.Body.Count;
            UpdateBufferRecord(buffer, record);
        }
    }

    private void UpdateBufferRecord(byte[] buffer, Record record)
    {
        records[buffer] = record;
        if (record.Length <= record.BufferLength / 2 && record.BufferLength > 0)
            sparse.Add(buffer);
        else
            sparse.Remove(buffer);
    }

    public void Clear()
    {
        for (var index = head; index < entries.Count; index++)
            entries[index].ReleaseLease();
        Position += Count;
        head = 0;
        chargedEnd = Position;
        chargedBytes = 0;
        unchargedBytes = 0;
        entries.Clear();
        entries.TrimExcess();
        records.Clear();
        records.TrimExcess();
        sparse.Clear();
        sparse.TrimExcess();
    }

    public void Compact()
    {
        if (Bytes <= MaxSharedBytes || sparse.Count == 0)
            return;
        foreach (var buffer in sparse)
        {
            var record = records[buffer];
            var end = (int)record.Length;
            var copy = new byte[end];
            // FIFO removal preserves the last position. Walk back only as far as the first remaining body.
            var last = head + (int)(record.Last - Position);
            var remainingCount = record.Count;
            for (var index = last; remainingCount > 0; index--)
            {
                var entry = entries[index];
                if (entry.Body.Array != buffer || entry.HasExclusiveBody)
                    continue;
                var start = end - entry.Body.Count;
                Buffer.BlockCopy(buffer, entry.Body.Offset, copy, start, end - start);
                entries[index] = entry.MoveBody(copy, start, end, record.Count == 1);
                end = start;
                remainingCount--;
            }
            chargedBytes -= record.BufferLength - copy.Length;
            records.Remove(buffer);
            // A single copied body has no other owners, even after it moves to the ready queue.
            if (record.Count != 1)
            {
                record.BufferLength = copy.Length;
                records.Add(copy, record);
            }
        }
        sparse.Clear();
    }
}
