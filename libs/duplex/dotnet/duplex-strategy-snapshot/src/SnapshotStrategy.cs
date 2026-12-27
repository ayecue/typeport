#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Internal.Snapshots;

namespace Typeport.Duplex.Strategy;

public sealed class SnapshotStrategy : IDeliveryStrategy<SnapshotOptions>
{
    private readonly Dictionary<object, Binding> bindings = new Dictionary<object, Binding>();
    private readonly LinkedList<Slot> slots = new LinkedList<Slot>();
    private readonly SnapshotLimits limits;
    private readonly DeliveryPolicy policy;
    private DeadlineIndex? deadlines;
    private long lastPosition;

    public SnapshotStrategy(SnapshotLimits limits)
        : this(limits, Snapshot.Propose) { }

    public SnapshotStrategy(SnapshotLimits limits, DeliveryPolicy policy)
    {
        if (!limits.IsValid)
            throw new ArgumentOutOfRangeException(nameof(limits));
        this.limits = limits;
        this.policy = policy ?? throw new ArgumentNullException(nameof(policy));
    }

    public SnapshotStats GetStats() => Stats.Copy();

    private SnapshotStats Stats { get; } = new SnapshotStats();
    public long Deadline { get; private set; } = long.MaxValue;
    public bool IsReady { get; private set; }

    public int Bind(object id, SnapshotOptions options)
    {
        if (!limits.Accepts(options))
            throw new ArgumentOutOfRangeException(nameof(options));

        bindings.Add(id, new Binding(options));
        return options.Limits.UpdateBytes;
    }

    public void Submit(IDeliverySubmission submission)
    {
        var binding = bindings[submission.Binding];
        var node = binding.FindSlot(submission.Key);
        var slot = node?.Value;
        var handle = slot?.Handle;
        var proposal = policy(binding.Describe(submission, slot));
        if (proposal.Kind == Disposition.Refuse)
            throw submission.Reject();

        // Both the policy and the transport's capacity query can change the binding or its slots.
        void Validate()
        {
            if (
                !bindings.TryGetValue(submission.Binding, out var active)
                || active != binding
                || binding.FindSlot(submission.Key) != node
                || slot?.Handle != handle
                || !binding.AcceptsProposal(proposal, slot, submission.Now)
            )
                throw submission.CreateUnavailable();
            if (!binding.FitsLimits(slot, submission.Bytes) || !FitsLimits(slot, submission.Bytes))
                throw submission.Reject();
        }

        Validate();
        submission.Store(
            next =>
            {
                Validate();
                Store(submission, binding, slot, proposal, next);
            },
            handle
        );
    }

    private bool FitsLimits(Slot? slot, int bytes) =>
        Stats.PendingBytes + bytes - (slot?.Bytes ?? 0) <= limits.Bytes
        && (slot != null || slots.Count < limits.Keys);

    private void Store(
        IDeliverySubmission submission,
        Binding binding,
        Slot? slot,
        Proposal proposal,
        object next
    )
    {
        var growth = submission.Bytes - (slot?.Bytes ?? 0);
        if (slot != null)
        {
            slot.Store(next, submission.Bytes, proposal.Expires);
            deadlines?.Update(slot.Leaf, slot.Deadline);
            Stats.Replaced++;
        }
        else
        {
            slot = new Slot(binding, submission.Key, next, ++lastPosition);
            binding.Slots.Add(submission.Key, slots.AddLast(slot));
            binding.Deadline = proposal.Deadline;
            slot.Store(next, submission.Bytes, proposal.Expires);
            if (deadlines != null && !deadlines.TryInsert(slot))
                deadlines = null;
        }
        Deadline = Math.Min(Deadline, slot.Deadline);
        binding.Bytes += growth;
        Stats.PendingBytes += growth;
        Stats.PendingKeys = slots.Count;
    }

    private void Remove(LinkedListNode<Slot> node)
    {
        var slot = node.Value;
        var binding = slot.Binding;
        slots.Remove(node);
        binding.Slots.Remove(slot.Key);
        binding.Bytes -= slot.Bytes;
        if (binding.Slots.Count == 0)
            binding.Deadline = long.MaxValue;
        Stats.PendingKeys--;
        Stats.PendingBytes -= slot.Bytes;
    }

    private void Refresh()
    {
        deadlines = null;
        Deadline = long.MaxValue;
        IsReady = false;
        foreach (var slot in slots)
        {
            Deadline = Math.Min(Deadline, slot.Deadline);
            IsReady |= slot.Eligible;
        }
    }

    public object? Invalidate(object id, uint key)
    {
        if (
            !bindings.TryGetValue(id, out var binding)
            || !binding.Slots.TryGetValue(key, out var node)
        )
            return null;
        Remove(node);
        Stats.Invalidated++;
        Refresh();
        return node.Value.Handle;
    }

    public void Release(object id)
    {
        if (!bindings.TryGetValue(id, out var binding))
            return;
        foreach (var node in binding.Slots.Values)
            slots.Remove(node);
        Stats.PendingBytes -= binding.Bytes;
        Stats.Invalidated += binding.Slots.Count;
        Stats.PendingKeys -= binding.Slots.Count;
        bindings.Remove(id);
        Refresh();
    }

    public void Flush(object id)
    {
        bindings[id].MarkEligible();
        Refresh();
    }

    // A callback can remove both the current node and its successor. Detached
    // LinkedList nodes lose their links, so recover the next surviving position.
    private LinkedListNode<Slot>? FindNext(LinkedListNode<Slot>? next)
    {
        if (next == null || next.List != null)
            return next;
        var node = slots.First;
        while (node != null && node.Value.Position <= next.Value.Position)
            node = node.Next;
        return node;
    }

    public void Advance(long now, Action<object> discard)
    {
        if (Deadline > now)
            return;
        var last = lastPosition;
        deadlines = null;
        try
        {
            var node = slots.First;
            while (node != null && node.Value.Position <= last)
            {
                var next = node.Next;
                var slot = node.Value;
                if (!slot.Visiting)
                {
                    if (slot.Expires <= now)
                        ProcessExpiry(node, discard);
                    else if (slot.Binding.Deadline <= now)
                        slot.Binding.MarkEligible();
                }
                node = FindNext(next);
            }
        }
        finally
        {
            Refresh();
        }
    }

    private void ProcessExpiry(LinkedListNode<Slot> node, Action<object> discard)
    {
        var slot = node.Value;
        var handle = slot.Handle;
        slot.Visiting = true;
        try
        {
            discard(handle);
        }
        finally
        {
            slot.Visiting = false;
        }
        if (node.List != slots || slot.Handle != handle)
            return;
        Remove(node);
        Stats.Expired++;
    }

    public void Select(Func<object, Selection> include)
    {
        var last = lastPosition;
        var count = 0;
        var changed = false;
        for (
            var node = slots.First;
            node != null && node.Value.Position <= last;
            node = FindNext(node)
        )
        {
            var current = node;
            node = node.Next;
            var slot = current.Value;
            if (!slot.Eligible || slot.Visiting)
                continue;
            var handle = slot.Handle;
            Selection result;
            slot.Visiting = true;
            try
            {
                result = include(handle);
            }
            catch
            {
                Refresh();
                throw;
            }
            finally
            {
                slot.Visiting = false;
            }
            if (current.List != slots || slot.Handle != handle)
                changed = true;
            else if (result == Selection.Accepted)
            {
                Remove(current);
                deadlines?.RemoveEligible(slot);
                Stats.Committed++;
                count++;
            }
            if (result == Selection.Full)
                break;
        }
        if (changed)
        {
            Refresh();
            return;
        }
        if (count == 0)
            return;
        // Competing ordered traffic can limit every selection to one frame.
        // Full batches need no index, and selection always follows key order.
        if (slots.Count == 0 || (deadlines == null && count > 1))
        {
            Refresh();
            return;
        }
        deadlines ??= new DeadlineIndex(slots);
        IsReady = deadlines.IsReady;
        Deadline = deadlines.Earliest;
    }
}
