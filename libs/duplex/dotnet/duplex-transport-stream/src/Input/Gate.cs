#nullable enable
using System;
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
    private readonly NonBlockingQuota nonBlocking;
    private Action? onWake;
    private int recordCount;
    private long byteCount;
    private int syncWaiters;
    private int refusedLength;
    private bool isPaused;
    private bool isClosed;
    private bool selectorWaiting;

    public InputGate() => nonBlocking = new NonBlockingQuota(this);

    public IRecordQuota NonBlocking => nonBlocking;

    public bool IsClosed => Volatile.Read(ref isClosed);

    public void SetWakeCallback(Action wake)
    {
        lock (syncRoot)
            onWake = wake;
    }

    /// <summary>Checks whether the selector may poll for more bytes without blocking.</summary>
    public bool CanRead(int unreadBytes)
    {
        if (
            !Volatile.Read(ref isClosed)
            && !Volatile.Read(ref isPaused)
            && (
                Volatile.Read(ref recordCount) == 0
                || (
                    Volatile.Read(ref recordCount) < MaxRecords
                    && Interlocked.Read(ref byteCount) + unreadBytes + 1 <= MaxBytes
                )
            )
        )
            return true;
        lock (syncRoot)
        {
            if (isClosed)
                return false;
            if (!isPaused && FitsQuota(unreadBytes + 1))
                return true;
            selectorWaiting = true;
            return false;
        }
    }

    /// <summary>Checks whether a previously refused record can now be drained.</summary>
    public bool CanResume()
    {
        lock (syncRoot)
        {
            if (isClosed)
                return false;
            if (!isPaused && FitsQuota(refusedLength))
                return true;
            selectorWaiting = true;
            return false;
        }
    }

    /// <summary>
    /// Blocks the reader thread before a read that adds to <paramref name="unreadBytes"/>. An empty gate accepts it, so
    /// a record of any length can complete. Returns false once the gate is closed.
    /// </summary>
    public bool AwaitQuota(int unreadBytes)
    {
        lock (syncRoot)
        {
            while (!isClosed && (isPaused || !FitsQuota(unreadBytes + 1)))
            {
                syncWaiters++;
                try
                {
                    Monitor.Wait(syncRoot);
                }
                finally
                {
                    syncWaiters--;
                }
            }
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
            {
                syncWaiters++;
                try
                {
                    Monitor.Wait(syncRoot);
                }
                finally
                {
                    syncWaiters--;
                }
            }
            if (isClosed)
                return false;
            recordCount++;
            byteCount += length;
            return true;
        }
    }

    private bool TryReserveNonBlocking(int length)
    {
        lock (syncRoot)
        {
            if (isClosed || isPaused || !FitsQuota(length))
            {
                refusedLength = length;
                selectorWaiting = !isClosed;
                return false;
            }
            recordCount++;
            byteCount += length;
            return true;
        }
    }

    public void Release(int length)
    {
        Action? wake;
        lock (syncRoot)
        {
            recordCount--;
            byteCount -= length;
            wake = SignalLocked(forceWake: false);
        }
        wake?.Invoke();
    }

    public void SetPause(bool value)
    {
        Action? wake;
        lock (syncRoot)
        {
            isPaused = value;
            wake = SignalLocked(forceWake: false);
        }
        wake?.Invoke();
    }

    public void Close()
    {
        Action? wake;
        lock (syncRoot)
        {
            isClosed = true;
            wake = SignalLocked(forceWake: true);
        }
        wake?.Invoke();
    }

    private Action? SignalLocked(bool forceWake)
    {
        if (syncWaiters > 0)
            Monitor.PulseAll(syncRoot);
        if (!forceWake && !selectorWaiting)
            return null;
        selectorWaiting = false;
        return onWake;
    }

    private bool FitsQuota(int length) =>
        recordCount == 0 || (recordCount < MaxRecords && byteCount + length <= MaxBytes);

    private sealed class NonBlockingQuota : IRecordQuota
    {
        private readonly InputGate gate;

        public NonBlockingQuota(InputGate gate) => this.gate = gate;

        public bool TryReserve(int length) => gate.TryReserveNonBlocking(length);

        public void Release(int length) => gate.Release(length);
    }
}
