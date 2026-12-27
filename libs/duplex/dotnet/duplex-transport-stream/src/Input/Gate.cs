#nullable enable
using System.Threading;
using Typeport.Typecast.Stream.Read;

namespace Typeport.Duplex.Internal.IO.Stream;

/// <summary>
/// Limits the records handed to the hub but not yet received by the transport, by count and by bytes. The bytes of an
/// incomplete record count too, so input exceeds <see cref="MaxBytes"/> by at most one read unless a longer record is
/// alone. The pause is independent: releasing records does not end it, and resuming does not raise the limits.
/// </summary>
internal sealed class InputGate : IRecordQuota
{
    public const int MaxRecords = 8;
    public const int MaxBytes = 256 * 1024;

    private readonly object syncRoot = new();
    private int recordCount;
    private long byteCount;
    private bool isPaused;
    private bool isClosed;

    /// <summary>
    /// Blocks the reader thread before a read that adds to <paramref name="unreadBytes"/>. An empty gate accepts it, so
    /// a record of any length can complete. Returns false once the gate is closed.
    /// </summary>
    public bool AwaitQuota(int unreadBytes)
    {
        lock (syncRoot)
        {
            while (!isClosed && (isPaused || !FitsQuota(unreadBytes + 1)))
                Monitor.Wait(syncRoot);
            return !isClosed;
        }
    }

    /// <summary>
    /// Blocks the reader thread until the record fits. An empty gate accepts a record of any length. Returns false once
    /// the gate is closed.
    /// </summary>
    public bool TryReserve(int length)
    {
        lock (syncRoot)
        {
            while (!isClosed && (isPaused || !FitsQuota(length)))
                Monitor.Wait(syncRoot);
            if (isClosed)
                return false;
            recordCount++;
            byteCount += length;
            return true;
        }
    }

    public void Release(int length)
    {
        lock (syncRoot)
        {
            recordCount--;
            byteCount -= length;
            Monitor.PulseAll(syncRoot);
        }
    }

    public void SetPause(bool value)
    {
        lock (syncRoot)
        {
            isPaused = value;
            Monitor.PulseAll(syncRoot);
        }
    }

    public void Close()
    {
        lock (syncRoot)
        {
            isClosed = true;
            Monitor.PulseAll(syncRoot);
        }
    }

    private bool FitsQuota(int length) =>
        recordCount == 0 || (recordCount < MaxRecords && byteCount + length <= MaxBytes);
}
