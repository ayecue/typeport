#nullable enable
using System;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class SubmissionCandidate : IDeliverySubmission
{
    private readonly DeliveryRegistry registry;
    private readonly PendingDelivery frame;
    private readonly Func<long> getOccupancy;
    private readonly MessageType type;
    private Action<object>? commit;
    private object? previous;
    private bool active;

    public SubmissionCandidate(
        DeliveryRegistry registry,
        PendingDelivery frame,
        MessageType type,
        long now,
        Func<long> getOccupancy
    )
    {
        this.registry = registry;
        this.frame = frame;
        this.type = type;
        Now = now;
        this.getOccupancy = getOccupancy;
    }

    public object Binding => frame.Binding.Id;
    public uint Key => frame.Key;
    public long Now { get; }
    public int Bytes => frame.Bytes.Length;

    public Exception Reject() => ChannelException.CreateRejection(ErrorCode.Overload);

    public Exception CreateUnavailable() => ChannelException.CreateUnavailable();

    private PendingDelivery? GetPrevious()
    {
        if (!registry.IsBound(frame.Binding, type))
            throw CreateUnavailable();
        if (previous == null)
            return null;
        if (
            !registry.Storage.TryGet(previous, out var old)
            || old.Binding != frame.Binding
            || old.Key != Key
        )
            throw CreateUnavailable();
        return old;
    }

    private void Validate()
    {
        var growth = Bytes - (GetPrevious()?.Bytes.Length ?? 0);
        if (growth <= 0)
            return;
        var occupancy = getOccupancy();
        // Reading driver occupancy can release the route or replace this handle.
        GetPrevious();
        var available = DeliveryLimits.MaxBufferedBytes - registry.Storage.PendingBytes - growth;
        if (available <= 0 || occupancy > available)
            throw Reject();
    }

    public void Store(Action<object> commit, object? previous = null)
    {
        if (!active)
            throw CreateUnavailable();
        if (commit == null)
            throw new ArgumentNullException(nameof(commit));
        // A capacity query can call back into the strategy before Store returns.
        active = false;
        this.previous = previous;
        Validate();
        this.commit = commit;
    }

    public DeliveryStatus Submit()
    {
        active = true;
        try
        {
            frame.Binding.Strategy.Submit(this);
        }
        finally
        {
            active = false;
        }
        if (commit == null)
            throw CreateUnavailable();
        Validate();
        var handle = new object();
        commit(handle);
        frame.OrderedEnd = GetPrevious()?.OrderedEnd;
        registry.Storage.Store(handle, frame, previous);
        return previous == null ? DeliveryStatus.Stored : DeliveryStatus.Replaced;
    }
}
