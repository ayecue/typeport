#nullable enable

namespace Typeport.Duplex.Internal.IO.Stream;

/// <summary>Records the first cause of the end and posts it to the transport, from any thread.</summary>
internal sealed class DisconnectReport
{
    private readonly object syncRoot = new();
    private IDriverReceiver? receiver;
    private FailureCategory? failure;
    private bool isRecorded;
    private bool isEndOfStream;
    private volatile bool isPosted;

    /// <summary>Posts an end that preceded the start.</summary>
    public void Attach(IDriverReceiver receiver)
    {
        lock (syncRoot)
        {
            this.receiver = receiver;
            if (!isRecorded)
                return;
        }
        PostRecorded(false);
    }

    public void Post(FailureCategory? cause) => Record(cause, false);

    public void PostEndOfStream() => Record(null, true);

    /// <summary>
    /// A local shutdown interrupts a posted EOF, unlike the exit of the writer thread. A stop must post before the hub
    /// closes, so this posts again if another thread has recorded the cause and not posted yet.
    /// </summary>
    public void PostLocal()
    {
        bool isInterrupted;
        lock (syncRoot)
        {
            isInterrupted = isEndOfStream;
            isEndOfStream = false;
            isRecorded = true;
        }
        PostRecorded(isInterrupted);
    }

    /// <summary>Ends the transport immediately if the caller owns the hub, with the first cause.</summary>
    public void HandleOnOwner()
    {
        IDriverReceiver? target;
        FailureCategory? cause;
        lock (syncRoot)
        {
            target = receiver;
            cause = failure;
        }
        if (target != null && target.Hub.IsCurrent)
            target.Disconnect(ErrorCode.ConnectionLoss, cause);
    }

    private void Record(FailureCategory? cause, bool atEndOfStream)
    {
        lock (syncRoot)
        {
            if (!isRecorded)
            {
                isRecorded = true;
                failure = cause;
                isEndOfStream = atEndOfStream;
            }
        }
        PostRecorded(false);
    }

    private void PostRecorded(bool isInterrupted)
    {
        IDriverReceiver? target;
        FailureCategory? cause;
        bool atEndOfStream;
        lock (syncRoot)
        {
            target = receiver;
            cause = failure;
            atEndOfStream = isEndOfStream;
        }
        // A later post could retain the ended driver until the hub runs again.
        if (target == null || (isPosted && !isInterrupted))
            return;
        if (
            atEndOfStream
                ? target.PostEndOfStream()
                : target.PostDisconnect(ErrorCode.ConnectionLoss, cause)
        )
            isPosted = true;
    }
}
