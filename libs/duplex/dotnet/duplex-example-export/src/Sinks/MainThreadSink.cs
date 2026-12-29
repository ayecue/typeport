using System;
using System.Collections.Concurrent;
using System.Threading;

namespace Typeport.Duplex.Example.Export;

/// <summary>
/// Prepares lines for a logger that only works on one thread, such as Unity's <c>Debug.Log</c>. Drops new lines while
/// that thread is behind.
/// </summary>
public sealed class MainThreadSink : IExportSink
{
    private readonly ConcurrentQueue<string> lines = new ConcurrentQueue<string>();
    private readonly int capacity;
    private int lineCount;
    private long droppedLines;

    public MainThreadSink(int capacity = 256)
    {
        if (capacity < 1)
            throw new ArgumentOutOfRangeException(nameof(capacity));
        this.capacity = capacity;
    }

    public long DroppedLines => Interlocked.Read(ref droppedLines);

    public void Export(ExportBatch batch) => BatchFormatter.Format(batch, Add);

    /// <summary>Call it once per frame, outside the hub's turn.</summary>
    public void Print(Action<string> print, int maxLines)
    {
        for (var count = 0; count < maxLines && lines.TryDequeue(out var line); count++)
        {
            Interlocked.Decrement(ref lineCount);
            print(line);
        }
    }

    private void Add(string line)
    {
        // Only the export thread adds lines, so the count can't grow after this check.
        if (Volatile.Read(ref lineCount) >= capacity)
        {
            Interlocked.Increment(ref droppedLines);
            return;
        }
        Interlocked.Increment(ref lineCount);
        lines.Enqueue(line);
    }
}
