#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Network;

/// <summary>
/// Resumes blocked writers in the order they started to wait. One request covers all of them: a driver notification, or
/// a shared timer if the driver cannot promise one.
/// </summary>
internal sealed class WriteResumeScheduler
{
    private const long FallbackMilliseconds = 10;

    private readonly Hub hub;
    private readonly IWriteNotifications? notifications;
    private readonly Func<bool> hasCapacity;
    private readonly Action resumeDelivery;
    private Action? resumeRecord;
    private readonly Action continueWrites;
    private readonly TransportPublisher? metrics;
    private readonly CapacityQueue waits = new();
    private CapacityWait? current;
    private bool admitted;
    private bool posted;
    private IDisposable? fallback;
    private long turn;
    private long revision;
    private bool isRequested;
    private bool isBlocked;
    private bool isDeliveryWaiting;
    private bool isResuming;
    private bool isClosed;

    public WriteResumeScheduler(
        Hub hub,
        IDriver driver,
        Func<bool> hasCapacity,
        Action resumeDelivery,
        TransportPublisher? metrics = null
    )
    {
        this.hub = hub;
        notifications = driver as IWriteNotifications;
        this.hasCapacity = hasCapacity;
        this.resumeDelivery = resumeDelivery;
        continueWrites = ContinueWrites;
        this.metrics = metrics;
    }

    /// <summary>Calls <paramref name="resume"/> once on the hub, unless the wait is disposed first.</summary>
    public IDisposable Wait(Action resume)
    {
        var wait = new CapacityWait(this, resume);
        try
        {
            Schedule(wait);
        }
        catch
        {
            wait.Dispose();
            throw;
        }
        return wait;
    }

    public void Schedule(CapacityWait wait)
    {
        if (isClosed)
            return;
        if (waits.Add(wait))
            wait.Turn = turn;
        // An earlier request for a queued wait may have failed.
        Request();
    }

    // Dispatch and delivery share the wakeup but do not compete for endpoint turns.
    public bool CanWrite(CapacityWait endpoint)
    {
        if (current == null && waits.First == null)
            return true;
        return CheckTurn(endpoint);
    }

    private bool CheckTurn(CapacityWait endpoint)
    {
        if (current != null)
            return current == endpoint && (!admitted || !waits.HasWaitingEndpoint(endpoint));
        return !waits.HasWaitingEndpoint(endpoint);
    }

    public void ConsumeTurn()
    {
        if (current != null)
            admitted = true;
    }

    public bool HasWaitingEndpoint() => current != null || waits.HasWaitingEndpoint();

    public bool HasQueuedChecks => waits.First != null;

    public (long Registrations, long Turn, bool Admitted) Priority =>
        (waits.Registrations, turn, admitted);

    public bool IsRecordWaiting => resumeRecord != null;

    public void WaitForRecord(Action resume)
    {
        if (isClosed)
            return;
        resumeRecord = resume;
        try
        {
            Request();
        }
        catch
        {
            if (!isRequested)
                resumeRecord = null;
            throw;
        }
    }

    public void Remove(CapacityWait wait)
    {
        if (waits.Remove(wait))
            CancelIdleRequest();
    }

    public void HandleDeliveryBlock(bool isWaiting)
    {
        if (isClosed || isDeliveryWaiting == isWaiting)
            return;
        isDeliveryWaiting = isWaiting;
        if (isWaiting)
            Request();
        else
            CancelIdleRequest();
    }

    /// <summary>
    /// Resumes at least one writer. Once capacity runs out the others retain their place, ahead of a writer that waits
    /// again.
    /// </summary>
    public void Resume()
    {
        if (isClosed || isResuming)
            return;
        CancelRequest();
        isResuming = true;
        turn++;
        var failure = new CallbackFailure();
        var progress = false;
        try
        {
            // Ordered output must be able to free space even if no endpoint can write.
            if (resumeRecord != null)
            {
                var resume = resumeRecord;
                resumeRecord = null;
                failure.Invoke(resume);
            }
            if (isDeliveryWaiting)
            {
                isDeliveryWaiting = false;
                failure.Invoke(resumeDelivery);
            }
            // The first writer checks for capacity itself, inside its own handling of driver failures.
            while (waits.First is CapacityWait wait && wait.Turn != turn)
            {
                waits.Remove(wait);
                current = wait.NeedsCapacity != null ? wait : null;
                admitted = false;
                failure.Invoke(wait.Resume);
                current = null;
                progress |= admitted;
                if (waits.First == null || (waits.First.Turn == turn && !progress))
                    break;
                if (!hasCapacity())
                {
                    // A spurious wakeup must preserve the endpoint's unused turn.
                    if (!admitted && wait.NeedsCapacity?.Invoke() == true)
                        waits.Prioritize(wait);
                    break;
                }
                // After a fair yield, another round may fit without a driver transition.
                if (waits.First?.Turn == turn && waits.HasWaitingEndpoint() && !posted)
                    posted = hub.Post(continueWrites);
            }
        }
        catch (Exception error)
        {
            failure.Add(error);
        }
        finally
        {
            isResuming = false;
            if (!HasWaiter())
                isBlocked = false;
            else if (!posted)
            {
                try
                {
                    Request();
                }
                catch (Exception error)
                {
                    failure.Add(error);
                }
            }
        }
        failure.ThrowOnFailure();
    }

    private void ContinueWrites()
    {
        posted = false;
        if (HasWaiter())
            Resume();
    }

    public void Close()
    {
        isClosed = true;
        waits.Clear();
        resumeRecord = null;
        isDeliveryWaiting = false;
        CancelRequest();
    }

    public bool HasWaiter() => waits.First != null || isDeliveryWaiting || IsRecordWaiting;

    /// <summary>
    /// Ends a blocked period. A resumed writer that finds no capacity waits again within the same period, so a resume
    /// ends it only if no writer waits afterwards.
    /// </summary>
    public void HandleCapacity()
    {
        if (!HasWaiter())
            isBlocked = false;
    }

    private void HandleBlock()
    {
        if (isBlocked)
            return;
        isBlocked = true;
        metrics?.RecordCapacityRequest();
    }

    private void CancelIdleRequest()
    {
        if (HasWaiter())
            return;
        CancelRequest();
        if (!isResuming)
            isBlocked = false;
    }

    private void CancelRequest()
    {
        revision++;
        isRequested = false;
        fallback?.Dispose();
        fallback = null;
    }

    private void Request()
    {
        if (isRequested || isResuming || isClosed || posted)
            return;
        isRequested = true;
        var request = ++revision;
        HandleBlock();
        var promised = false;
        try
        {
            promised = notifications?.TryRequestNotification() == true;
        }
        finally
        {
            // A throwing driver may have registered another writer before it failed.
            if (!promised && revision == request)
                ScheduleFallback(request);
        }
    }

    private void ScheduleFallback(long request)
    {
        try
        {
            var timer = hub.Schedule(
                FallbackMilliseconds,
                () =>
                {
                    if (revision == request)
                        Resume();
                }
            );
            if (revision == request)
                fallback = timer;
            else
                timer.Dispose();
        }
        catch
        {
            if (revision == request)
                CancelRequest();
            throw;
        }
    }
}
