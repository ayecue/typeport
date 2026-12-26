#nullable enable
using System;
using System.Net.WebSockets;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.IO.WebSocket;
using Socket = System.Net.WebSockets.WebSocket;

namespace Typeport.Duplex.Internal.IO.WebSocket;

/// <summary>
/// Sends one record at a time as one binary message. Only the hub reads and changes the pending record, so a record
/// remains pending until its completion runs there.
/// </summary>
internal sealed class RecordSender
{
    private readonly Socket socket;
    private readonly WebSocketLimits limits;
    private readonly Func<bool> tryFail;
    private readonly Action<ErrorCode, FailureCategory> handleFailure;
    private readonly SemaphoreSlim writes = new(1, 1);
    private bool isPending;
    private bool isNotificationRequested;

    /// <param name="tryFail">Ends the driver after a failure that <see cref="Send"/> itself reports.</param>
    /// <param name="handleFailure">Reports a later failure, away from the hub.</param>
    public RecordSender(
        Socket socket,
        WebSocketLimits limits,
        Func<bool> tryFail,
        Action<ErrorCode, FailureCategory> handleFailure
    )
    {
        this.socket = socket;
        this.limits = limits;
        this.tryFail = tryFail;
        this.handleFailure = handleFailure;
    }

    public long PendingBytes { get; private set; }

    public RecordCapacity GetCapacity() =>
        new(isPending ? 0 : limits.MaxPendingBytes, limits.MaxPendingBytes);

    public Submission Send(IDriverReceiver receiver, byte[] record, ulong sequence)
    {
        if (isPending || record.Length > limits.MaxPendingBytes)
            return Fail(ErrorCode.Overload);
        isPending = true;
        PendingBytes = record.Length;
        // A concurrent close prevents this write. The disconnect it posts settles the record.
        if (!writes.Wait(0))
            return Submission.Pending;
        ValueTask write;
        bool isComplete;
        try
        {
            write = socket.SendAsync(
                new ReadOnlyMemory<byte>(record),
                WebSocketMessageType.Binary,
                endOfMessage: true,
                CancellationToken.None
            );
            // A ValueTask permits a single await, so check its state only here.
            isComplete = write.IsCompleted;
            if (isComplete)
                write.GetAwaiter().GetResult();
        }
        catch (Exception)
        {
            writes.Release();
            ReleaseRecord();
            return Fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
        }
        if (isComplete)
        {
            writes.Release();
            ReleaseRecord();
            return Submission.Complete;
        }
        _ = AwaitWriteAsync(receiver, write, sequence);
        return Submission.Pending;
    }

    /// <summary>Completes once the pending write has, and prevents any other.</summary>
    public Task CloseAsync() => writes.WaitAsync();

    public bool TryRequestNotification() => isNotificationRequested = isPending;

    /// <summary>
    /// The driver can end on another thread while the hub submits a record. The disconnect posted then settles the
    /// record and preserves the first cause.
    /// </summary>
    private Submission Fail(ErrorCode reason, FailureCategory? failure = null) =>
        tryFail() ? Submission.Fail(reason, failure) : Submission.Pending;

    private async Task AwaitWriteAsync(IDriverReceiver receiver, ValueTask write, ulong sequence)
    {
        try
        {
            await write.ConfigureAwait(false);
        }
        catch (Exception)
        {
            writes.Release();
            handleFailure(ErrorCode.ConnectionLoss, FailureCategory.Write);
            receiver.Hub.Post(ReleaseRecord);
            return;
        }
        writes.Release();
        receiver.Hub.Post(() => HandleWrite(receiver, sequence));
    }

    private void HandleWrite(IDriverReceiver receiver, ulong sequence)
    {
        var isRequested = isNotificationRequested;
        ReleaseRecord();
        try
        {
            receiver.CompleteWrite(sequence);
        }
        finally
        {
            if (isRequested)
                receiver.ResumeWrites();
        }
    }

    private void ReleaseRecord()
    {
        isPending = false;
        isNotificationRequested = false;
        PendingBytes = 0;
    }
}
