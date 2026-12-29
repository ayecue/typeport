using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Example.Export;

/// <summary>Samples a bounded number of entries per batch and continues after them in the next one.</summary>
internal sealed class SampleRotation<TEntry>
    where TEntry : ISampledEntry
{
    private readonly List<TEntry> entries = new List<TEntry>();
    private readonly int capacity;
    private readonly int batchLimit;
    private int next;

    public SampleRotation(int capacity, int batchLimit)
    {
        this.capacity = capacity;
        this.batchLimit = batchLimit;
    }

    public IReadOnlyList<TEntry> Entries => entries;

    public bool HasRemainingCapacity => entries.Count < capacity;

    public void Add(TEntry entry) => entries.Add(entry);

    public void Capture(ExportBatch batch, long time)
    {
        for (var count = Math.Min(batchLimit, entries.Count); count > 0; count--)
        {
            if (next >= entries.Count)
                next = 0;
            var entry = entries[next];
            entry.Capture(batch, time);
            if (entry.IsDrained)
                entries.RemoveAt(next);
            else
                next++;
        }
    }

    public void Clear() => entries.Clear();
}
