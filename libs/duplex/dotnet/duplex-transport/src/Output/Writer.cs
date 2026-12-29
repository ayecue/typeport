#nullable enable
using System;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class TransportWriter
{
    private readonly Hub hub;
    private readonly BatchSender sender;
    private readonly Action<byte[]> send;
    private readonly Egress egress;
    private readonly FlushSchedule flushes;
    private readonly TransportCapacity capacity;
    private readonly DeliveryClock clock;
    private readonly WriteResumeScheduler wakeups;
    private Action? checkShutdown;
    private DeliveryRegistry? delivery;
    private bool isClosed;
    private bool frameUsesTurn;
    private bool isFlushing;
    private long deliveryRevision;

    public TransportWriter(
        Hub hub,
        IDriver driver,
        BatchSender sender,
        FlushSchedule flushes,
        TransportPublisher? metrics,
        IOrderedStrategy? orderedStrategy = null
    )
    {
        this.hub = hub;
        this.sender = sender;
        this.flushes = flushes;
        egress = new Egress(orderedStrategy);
        send = sender.SendApplication;
        capacity = new TransportCapacity(egress, driver, metrics);
        clock = new DeliveryClock(hub, () => ScheduleDelivery());
        wakeups = new WriteResumeScheduler(
            hub,
            driver,
            HasCapacity,
            () => ScheduleDelivery(),
            metrics
        );
        sender.SetCapacityRequest(WaitForRecord);
    }

    public long OrderedBytes => egress.PendingBytes;

    public long StrategyBytes => delivery?.Storage.PendingBytes ?? 0;

    public bool IsWaitingForCapacity => wakeups.HasWaiter();

    // Output queued before the handshake cannot make progress on a flush turn.
    public bool IsIdle() => egress.IsEmpty || isFlushing || !CanFlush();

    private bool CanFlush() => !wakeups.IsRecordWaiting && !egress.IsEncoding() && sender.CanSend();

    public bool HasOutput() => !egress.IsEmpty;

    // A final record can complete on a timer or scheduled flush with no further driver callback.
    public void SetShutdownCheck(Action check) => checkShutdown = check;

    /// <summary>Calls <paramref name="resume"/> once on the hub when capacity may have returned.</summary>
    public IDisposable WaitForCapacity(Action resume) => wakeups.Wait(resume);

    public CapacityWait CreateEndpointWait(Action resume, Func<bool> needsCapacity) =>
        new CapacityWait(wakeups, resume, needsCapacity);

    public void ResumeWrites()
    {
        wakeups.Resume();
        if (!IsIdle() || (delivery?.IsReady == true && sender.CanSend()))
            flushes.Schedule();
    }

    private void WaitForRecord() => wakeups.WaitForRecord(ResumeRecord);

    private void ResumeRecord()
    {
        sender.ResumeWrites();
        if (egress.HasDeferredRecord && !isFlushing)
        {
            Flush();
            if (!IsIdle())
                flushes.Schedule();
        }
        else if (!egress.IsEmpty || delivery?.IsReady == true)
            flushes.Schedule();
        else if (!sender.HasPendingOutput && !isClosed)
            checkShutdown?.Invoke();
    }

    public bool QueriesDriver => capacity.QueriesDriver;

    public bool HasCapacity(CapacityWait endpoint) =>
        CanBegin() && wakeups.CanWrite(endpoint) && CheckCapacity(endpoint);

    private bool CanBegin() => !isClosed && !egress.IsEncoding();

    public bool HasCapacity() => CheckCapacity(null);

    private bool CheckCapacity(CapacityWait? endpoint)
    {
        if (!CanBegin())
            return false;
        var bytes = capacity.GetOrderedBytes();
        if (!CanBegin() || bytes >= DeliveryLimits.MaxBufferedBytes - StrategyBytes)
            return false;
        if (endpoint != null && QueriesDriver && wakeups.HasQueuedChecks)
        {
            if (!wakeups.CanWrite(endpoint) || !CanBegin())
                return false;
            if (
                GetBytesAfterPriorityCheck() >= DeliveryLimits.MaxBufferedBytes - StrategyBytes
                || !CanBegin()
            )
                return false;
        }
        wakeups.HandleCapacity();
        return true;
    }

    // A waiting endpoint can commit and flush while reporting whether it still needs capacity.
    // If the fresh driver query changes priority again, yield instead of probing indefinitely.
    private long GetBytesAfterPriorityCheck()
    {
        var priority = wakeups.Priority;
        var bytes = capacity.GetOrderedBytes();
        return priority == wakeups.Priority ? bytes : DeliveryLimits.MaxBufferedBytes;
    }

    /// <summary>Identifies the last frame begun, so a stale transaction can't end a later one.</summary>
    public long FrameNumber { get; private set; }

    public FrameEncoder? TryBegin(
        CapacityWait? endpoint,
        SliceRoute route,
        ushort minor,
        long maxFrame
    )
    {
        if (endpoint == null ? !HasCapacity() : !HasCapacity(endpoint))
            return null;
        // An immediate control can reenter during another endpoint's capacity check.
        frameUsesTurn = endpoint != null;
        FrameNumber++;
        return egress.Begin(route, minor, maxFrame);
    }

    public void CancelFrame(long number)
    {
        if (number != FrameNumber || !egress.IsEncoding())
            return;
        egress.CancelFrame();
        if (!egress.IsEmpty || delivery != null)
            flushes.Schedule();
    }

    public void CommitFrame(long number)
    {
        if (number != FrameNumber || !egress.CommitFrame())
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        FinishCommit();
    }

    public void CommitFrame(long number, FrameEncoder scratch)
    {
        if (number != FrameNumber || !egress.CommitFrame(scratch))
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        FinishCommit();
    }

    public void CommitStreamItem(long number, byte itemKind, uint id, byte[] body, int length)
    {
        if (number != FrameNumber || !egress.CommitStreamItem(itemKind, id, body, length))
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        FinishCommit();
    }

    private void FinishCommit()
    {
        if (delivery?.IsAdvancing == true)
            delivery.HandleWriteDuringAdvance();
        if (frameUsesTurn)
            wakeups.ConsumeTurn();
    }

    public void AcceptBuilder() => wakeups.ConsumeTurn();

    public void ScheduleFlush()
    {
        flushes.Schedule();
        if (egress.IsFull)
        {
            Flush();
        }
    }

    public void Register(IDeliveryStrategy strategy) =>
        (delivery ??= new DeliveryRegistry()).Register(strategy);

    private DeliveryRegistry GetDelivery() =>
        delivery ?? throw ChannelException.CreateUnavailable();

    public void Bind<TStrategy, TOptions>(
        SliceRoute route,
        MessageType type,
        TOptions options,
        Func<bool> isCurrent
    )
        where TStrategy : class, IDeliveryStrategy<TOptions> =>
        GetDelivery().Bind<TStrategy, TOptions>(route, type, options, isCurrent);

    public StrategyBinding GetBinding(SliceRoute route, MessageType type) =>
        GetDelivery().GetBinding(route, type);

    public DeliveryStatus SubmitDelivery(
        StrategyBinding binding,
        MessageType type,
        uint key,
        byte[] frame
    )
    {
        var current = GetDelivery();
        long GetOccupancy()
        {
            if (current != delivery)
                throw ChannelException.CreateUnavailable();
            if (wakeups.HasWaitingEndpoint())
                return DeliveryLimits.MaxBufferedBytes;
            return GetBytesAfterPriorityCheck();
        }
        try
        {
            return current.Submit(binding, type, key, frame, hub.Now, GetOccupancy);
        }
        finally
        {
            ScheduleDelivery();
        }
    }

    public bool Invalidate(SliceRoute route, MessageType type, uint key)
    {
        if (delivery?.Invalidate(route, type, key) != true)
            return false;
        ScheduleDelivery();
        return true;
    }

    public void FlushDelivery(SliceRoute route)
    {
        delivery?.Flush(route);
        ScheduleDelivery();
    }

    private void ScheduleDelivery(bool canProgress = true)
    {
        var registry = delivery;
        // Whoever advances the strategies schedules once all of them have finished.
        if (registry == null || registry.IsAdvancing)
            return;
        var revision = ++deliveryRevision;
        var deadline = registry.GetDeadline();
        var isBlocked = false;
        if (canProgress && !wakeups.IsRecordWaiting && sender.CanSend() && registry.IsReady)
        {
            isBlocked = capacity.IsDriverFull();
            if (!isBlocked)
            {
                wakeups.HandleCapacity();
                flushes.Schedule();
            }
        }
        if (delivery != registry || deliveryRevision != revision)
            return;
        clock.Schedule(registry, deadline);
        if (delivery == registry && deliveryRevision == revision)
            wakeups.HandleDeliveryBlock(isBlocked);
    }

    public void Release(SliceRoute route)
    {
        if (isClosed)
            return;
        egress.Aliases.Release(route);
        delivery?.Release(route);
        ScheduleDelivery();
    }

    public void RequestPromptFlush()
    {
        if (flushes.RequestPrompt())
            FlushRecord(true);
    }

    public void Flush()
    {
        flushes.BeginTurn();
        FlushRecord(false);
    }

    private void FlushRecord(bool prompt)
    {
        if (isFlushing)
            return;
        isFlushing = true;
        try
        {
            if (!CanFlush())
                return;
            var registry = prompt ? null : delivery;
            var blocked = false;
            if (registry != null)
            {
                AdvanceDelivery(registry);
                blocked = capacity.IsDriverFull();
            }
            if (isClosed)
                return;
            if (egress.IsEmpty && (registry == null || blocked || !registry.IsReady))
            {
                if (registry != null)
                    ScheduleDelivery(blocked);
                return;
            }
            var available = sender.GetBatchCapacity();
            if (!CanFlush())
                return;
            if (registry != null && !blocked)
                SelectDelivery(registry);
            if (registry != null && !CanFlush())
                return;
            var hadOutput = !egress.IsEmpty;
            egress.Flush(send, available);
            if (egress.HasDeferredRecord)
                WaitForRecord();
            // IsReady alone does not guarantee that Select returned a usable handle.
            if (registry != null)
                ScheduleDelivery(hadOutput || blocked);
            if (egress.IsEmpty && !sender.HasPendingOutput && !isClosed)
                checkShutdown?.Invoke();
        }
        finally
        {
            isFlushing = false;
        }
    }

    private void SelectDelivery(DeliveryRegistry registry)
    {
        try
        {
            egress.SelectDelivery(registry);
        }
        catch
        {
            if (!egress.IsEmpty)
                flushes.Schedule();
            throw;
        }
    }

    private void AdvanceDelivery(DeliveryRegistry registry)
    {
        try
        {
            registry.Advance(hub.Now);
        }
        catch
        {
            ScheduleDelivery();
            throw;
        }
    }

    public void FlushAll()
    {
        while (!IsIdle())
            Flush();
    }

    public void Clear()
    {
        isClosed = true;
        sender.Clear();
        clock.Cancel();
        wakeups.Close();
        var registry = delivery;
        delivery = null;
        egress.Clear();
        registry?.Clear();
    }
}
