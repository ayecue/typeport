#nullable enable
using System;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Scheduler;

namespace Typeport.Duplex.Internal.Network;

internal sealed class TransportWork
{
    private readonly Hub hub;
    private readonly IScheduledTransport target;
    private readonly InputRetention work = new();
    private readonly TransportWriter writer;
    private IDisposable? wait;
    private long revision;
    private bool waiting;
    private bool requiresCapacityCheck;
    private readonly ReadPressure pressure;
    private bool isAwaitingTurn;

    public TransportWork(
        Hub hub,
        IScheduledTransport target,
        IDriver driver,
        TransportWriter writer,
        TransportPublisher? metrics
    )
    {
        this.hub = hub;
        this.target = target;
        this.writer = writer;
        pressure = new ReadPressure(driver, metrics);
        Order = new FragmentOrder(this);
    }

    public FragmentOrder Order { get; }

    public bool AreReadsPaused => pressure.IsPaused;

    public int ReadyCount => work.Count;

    public bool HasWork() => work.Count > 0 && (!waiting || requiresCapacityCheck);

    public void Clear()
    {
        work.Clear();
        CancelWait();
        Order.Clear();
        pressure.HandleDispatch(0);
        pressure.HandleBytes(0);
    }

    /// <summary>Follows the dispatch of a received record, so only messages that have to wait are copied.</summary>
    public void HandleReceive()
    {
        Order.CompactNewInput();
        work.Compact();
        pressure.HandleBytes(GetRunnableBytes());
    }

    private long GetRunnableBytes() => waiting ? 0 : work.Bytes;

    internal int HandleWork(int limit)
    {
        var handledCount = 0;
        // The cycle checks the budget directly before the first message.
        var checkBudget = false;
        try
        {
            while (work.Count > 0 && handledCount < limit)
            {
                if (checkBudget && hub.Budget.IsExhausted())
                    break;
                checkBudget = true;
                var candidate = work.Peek().CapacityWork;
                var reject = false;
                if (candidate != null)
                {
                    // Readiness and the driver's byte count can both reenter or revoke the route.
                    var position = work.Position;
                    var needsCapacity = RequiresCapacity(candidate, position);
                    if (!IsCurrent(position))
                        continue;
                    if (needsCapacity && !writer.HasCapacity() && IsCurrent(position))
                    {
                        reject = RequiresCapacity(candidate, position);
                        if (reject && IsCurrent(position) && !pressure.HasExcessMessages)
                        {
                            WaitForCapacity();
                            if (
                                pressure.HasExcessMessages
                                || !IsCurrent(position)
                                || !RequiresCapacity(candidate, position)
                            )
                                CancelWait();
                            break;
                        }
                    }
                    if (!IsCurrent(position))
                        continue;
                    if (hub.Budget.IsExhausted())
                        break;
                }
                if (wait != null)
                {
                    // The read-control callback can change the head or consume capacity.
                    ResumeDispatch();
                    continue;
                }
                hub.Budget.Spend();
                handledCount++;
                var entry = work.Dequeue();
                try
                {
                    if (reject)
                        candidate!.Reject(ErrorCode.Overload);
                    else
                        entry.Dispatch();
                }
                finally
                {
                    entry.ReleaseLease();
                }
                pressure.HandleDispatch(work.Count);
            }
        }
        finally
        {
            // A driver can deliver input while it resumes, so check for work afterwards.
            try
            {
                pressure.HandleDispatch(work.Count);
                pressure.HandleBytes(GetRunnableBytes());
            }
            finally
            {
                isAwaitingTurn = HasWork();
            }
        }
        return handledCount;
    }

    private bool IsCurrent(long position) =>
        work.Position == position && work.Count != 0 && !work.Peek().IsRevoked;

    private bool RequiresCapacity(ICapacityWork candidate, long position)
    {
        try
        {
            return candidate.RequiresCapacity;
        }
        catch
        {
            // Retrying a failed callback at the head would prevent every other route from running.
            if (work.Position == position && work.Count > 0)
            {
                CancelWait();
                hub.Budget.Spend();
                work.Dequeue().ReleaseLease();
            }
            throw;
        }
    }

    private void WaitForCapacity()
    {
        // The driver can deliver more input before returning the registration.
        waiting = true;
        requiresCapacityCheck = false;
        if (wait != null)
            return;
        work.Compact();
        var registration = ++revision;
        IDisposable next;
        try
        {
            next = writer.WaitForCapacity(ResumeDispatch);
        }
        catch
        {
            CancelWait();
            throw;
        }
        if (registration == revision)
            wait = next;
        else
            next.Dispose();
    }

    private void CancelWait()
    {
        waiting = false;
        revision++;
        wait?.Dispose();
        wait = null;
    }

    public void ResumeDispatch(EndpointDispatch owner)
    {
        if (waiting && work.Count > 0 && work.Peek().Owner == owner)
            ResumeDispatch();
    }

    private void ResumeDispatch()
    {
        var wasWaiting = waiting;
        CancelWait();
        RequestTurn();
        if (wasWaiting)
            pressure.HandleBytes(GetRunnableBytes());
    }

    private void RequestTurn()
    {
        requiresCapacityCheck = waiting;
        if (isAwaitingTurn || work.Count == 0)
            return;
        isAwaitingTurn = true;
        hub.AddTransportWithWork(target);
    }

    public void AddReady(DispatchEntry task)
    {
        Enqueue(task);
        Schedule();
    }

    public void Enqueue(DispatchEntry entry) => work.Enqueue(entry);

    public void ScheduleRelease()
    {
        work.Compact();
        Schedule();
        pressure.HandleBytes(GetRunnableBytes());
    }

    private void Schedule()
    {
        try
        {
            pressure.HandleEnqueue(work.Count);
        }
        finally
        {
            // Check the head again on fresh input without registering another capacity wait.
            RequestTurn();
        }
    }
}
