#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Internal.Snapshots;

namespace Typeport.Duplex.Strategy;

public sealed class Snapshots : IDeliveryStrategy<SnapshotOptions>
{
    private readonly Dictionary<object, Binding> bindings = new Dictionary<object, Binding>();
    private readonly LinkedList<Slot> slots = new LinkedList<Slot>();
    private readonly SnapshotLimits limits;
    private readonly DeliveryPolicy policy;

    public Snapshots(SnapshotLimits limits)
        : this(limits, Snapshot.Propose) { }

    public Snapshots(SnapshotLimits limits, DeliveryPolicy policy)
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

    public void Offer(IOffer offer)
    {
        var binding = bindings[offer.Binding];
        var node = binding.FindSlot(offer.Key);
        var slot = node?.Value;
        var handle = slot?.Handle;
        var proposal = policy(binding.Describe(offer, slot));
        if (proposal.Kind == Disposition.Refuse)
            throw offer.Reject();

        // Both the policy and the transport's capacity query can change the binding or its slots.
        void Validate()
        {
            if (
                !bindings.TryGetValue(offer.Binding, out var active)
                || active != binding
                || binding.FindSlot(offer.Key) != node
                || slot?.Handle != handle
                || !binding.AcceptsProposal(proposal, slot, offer.Now)
            )
                throw offer.Unavailable();
            if (!binding.HasRoom(slot, offer.Bytes) || !HasRoom(slot, offer.Bytes))
                throw offer.Reject();
        }

        Validate();
        offer.Store(
            next =>
            {
                Validate();
                Store(offer, binding, slot, proposal, next);
            },
            handle
        );
    }

    private bool HasRoom(Slot? slot, int bytes) =>
        Stats.PendingBytes + bytes - (slot?.Bytes ?? 0) <= limits.Bytes
        && (slot != null || slots.Count < limits.Keys);

    private void Store(IOffer offer, Binding binding, Slot? slot, Proposal proposal, object next)
    {
        var growth = offer.Bytes - (slot?.Bytes ?? 0);
        if (slot != null)
        {
            Stats.Replaced++;
        }
        else
        {
            slot = new Slot(binding, offer.Key, next);
            binding.Slots.Add(offer.Key, slots.AddLast(slot));
            binding.Deadline = proposal.Deadline;
        }
        slot.Store(next, offer.Bytes, proposal.Expires);
        Deadline = Math.Min(Deadline, Math.Min(binding.Deadline, slot.Expires));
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
        Deadline = long.MaxValue;
        IsReady = false;
        foreach (var slot in slots)
        {
            Deadline = Math.Min(Deadline, Math.Min(slot.Expires, slot.Binding.Deadline));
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

    public void Advance(long now, Action<object> discard)
    {
        if (Deadline > now)
            return;
        var node = slots.First;
        while (node != null)
        {
            var next = node.Next;
            var slot = node.Value;
            if (slot.Expires <= now)
            {
                discard(slot.Handle);
                Remove(node);
                Stats.Expired++;
            }
            else if (slot.Binding.Deadline <= now)
            {
                slot.Binding.MarkEligible();
            }
            node = next;
        }
        Refresh();
    }

    public void Select(Func<object, Selection> include)
    {
        var node = slots.First;
        var changed = false;
        while (node != null)
        {
            var current = node;
            node = node.Next;
            if (!current.Value.Eligible)
                continue;
            var result = include(current.Value.Handle);
            if (result == Selection.Full)
                break;
            if (result == Selection.Blocked)
                continue;
            Remove(current);
            Stats.Committed++;
            changed = true;
        }
        if (changed)
            Refresh();
    }
}
