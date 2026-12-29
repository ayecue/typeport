#nullable enable
using System.Threading.Tasks;

namespace Typeport.Duplex.Internal.IO.WebSocket;

/// <summary>
/// Limits the records posted to the hub but not yet received by the transport, by count and by bytes. The bytes of an
/// incomplete message count too, unless no record is posted. The pause is independent of both limits. Supports one
/// waiting reader.
/// </summary>
internal sealed class InputGate
{
    private const int MaxRecords = 8;
    private const int MaxBytes = 256 * 1024;

    private readonly object syncRoot = new();
    private TaskCompletionSource<bool>? change;
    private int recordCount;
    private long byteCount;
    private bool isPaused;
    private bool isClosed;

    /// <summary>Returns false once the gate is closed.</summary>
    public ValueTask<bool> WaitForCapacityAsync(int unreadBytes) =>
        WaitAsync(unreadBytes + 1L, isRecord: false);

    /// <summary>Returns false once the gate is closed. Otherwise the record needs a <see cref="Release"/>.</summary>
    public ValueTask<bool> ReserveAsync(int length) => WaitAsync(length, isRecord: true);

    public void Release(int length)
    {
        lock (syncRoot)
        {
            recordCount--;
            byteCount -= length;
            HandleChange();
        }
    }

    public void SetPause(bool value)
    {
        lock (syncRoot)
        {
            isPaused = value;
            HandleChange();
        }
    }

    public void Close()
    {
        lock (syncRoot)
        {
            isClosed = true;
            HandleChange();
        }
    }

    private async ValueTask<bool> WaitAsync(long length, bool isRecord)
    {
        while (true)
        {
            Task next;
            lock (syncRoot)
            {
                if (isClosed)
                    return false;
                if (!isPaused && HasCapacity(length))
                {
                    if (isRecord)
                    {
                        recordCount++;
                        byteCount += length;
                    }
                    return true;
                }
                change ??= new TaskCompletionSource<bool>(
                    TaskCreationOptions.RunContinuationsAsynchronously
                );
                next = change.Task;
            }
            await next.ConfigureAwait(false);
        }
    }

    private bool HasCapacity(long length) =>
        recordCount == 0 || (recordCount < MaxRecords && byteCount + length <= MaxBytes);

    private void HandleChange()
    {
        change?.TrySetResult(true);
        change = null;
    }
}
