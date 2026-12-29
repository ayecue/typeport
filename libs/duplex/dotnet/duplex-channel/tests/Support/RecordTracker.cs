using System.Runtime.CompilerServices;

namespace Typeport.Duplex.Tests.Support;

/// <summary>Measures the received records that are still reachable, without relying on the transport's own accounting.</summary>
internal sealed class RecordTracker(Transport transport)
{
    private readonly List<WeakReference<byte[]>> records = [];

    /// <summary>A separate frame, so no local of the caller references the record.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public int Receive(Func<byte[]> encode)
    {
        var record = encode();
        records.Add(new WeakReference<byte[]>(record));
        transport.Receive(record);
        return record.Length;
    }

    public long MeasureBytes()
    {
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
        return records.Sum(GetLength);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static long GetLength(WeakReference<byte[]> record) =>
        record.TryGetTarget(out var bytes) ? bytes.Length : 0;
}
