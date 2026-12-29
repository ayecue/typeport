#nullable enable
using System.Collections.Generic;

namespace Typeport.Duplex.Internal.Scheduler;

internal sealed class FlushSet
{
    private readonly Queue<(IScheduledTransport Transport, bool Resuming)> otherTransports = new();
    private (IScheduledTransport? Transport, bool Resuming) next;
    private int remaining;
    private bool isStopped;

    public bool IsFlushing => remaining > 0;

    public bool HasPending() => next.Transport != null;

    public void Add(IScheduledTransport transport, bool resuming = false)
    {
        if (isStopped || transport.HasFlushRequest)
            return;
        transport.HasFlushRequest = true;
        if (next.Transport == null)
            next = (transport, resuming);
        else
            otherTransports.Enqueue((transport, resuming));
    }

    public void BeginTurn()
    {
        // A flush may schedule even a later member of this turn for the next one.
        if (next.Transport == null)
            return;
        remaining = 1 + otherTransports.Count;
        next.Transport.HasFlushRequest = false;
        if (remaining == 1)
            return;
        foreach (var (transport, _) in otherTransports)
            transport.HasFlushRequest = false;
    }

    public void FlushNext()
    {
        remaining--;
        var transport = next.Transport!;
        var resumeOnFailure = !next.Resuming;
        next = otherTransports.Count == 0 ? default : otherTransports.Dequeue();
        // Catching and rethrowing would unwind callback scopes before an outer driver's filters run.
        try
        {
            transport.Flush();
            resumeOnFailure = false;
        }
        finally
        {
            // Give unsent output one more turn without spinning a dedicated hub on repeated failures.
            if (
                resumeOnFailure
                && !isStopped
                && !transport.HasFlushRequest
                && !IsIdleAfterFailure(transport)
            )
                Add(transport, resuming: true);
        }
        if (!isStopped && !transport.IsIdle())
            Add(transport);
    }

    private static bool IsIdleAfterFailure(IScheduledTransport transport)
    {
        try
        {
            return transport.IsIdle();
        }
        catch
        {
            // A readiness callback must not replace the flush exception.
            return false;
        }
    }

    public void Stop()
    {
        isStopped = true;
        remaining = 0;
        if (next.Transport != null)
            next.Transport.HasFlushRequest = false;
        next = default;
        while (otherTransports.Count > 0)
            otherTransports.Dequeue().Transport.HasFlushRequest = false;
    }
}
