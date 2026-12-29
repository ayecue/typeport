#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Snapshots;

internal sealed class Binding
{
    public Binding(SnapshotOptions options)
    {
        Options = options;
    }

    public SnapshotOptions Options { get; }
    public Dictionary<uint, LinkedListNode<Slot>> Slots { get; } =
        new Dictionary<uint, LinkedListNode<Slot>>();
    public int Bytes { get; set; }
    public long Deadline { get; set; } = long.MaxValue;

    public LinkedListNode<Slot>? FindSlot(uint key) =>
        Slots.TryGetValue(key, out var node) ? node : null;

    public Update Describe(IDeliverySubmission submission, Slot? slot) =>
        new Update(
            submission.Key,
            submission.Bytes,
            submission.Now,
            Options.Interval,
            Options.MaxAge,
            Deadline,
            slot?.Describe()
        );

    public bool AcceptsProposal(Proposal proposal, Slot? slot, long now)
    {
        if (proposal.Expires <= now || proposal.Expires > now + Options.MaxAge)
            return false;
        if (slot != null)
            return proposal.Kind == Disposition.Replace && proposal.Handle == slot.Handle;
        return proposal.Kind == Disposition.Insert
            && proposal.Deadline >= now
            && proposal.Deadline <= Deadline;
    }

    public bool FitsLimits(Slot? slot, int bytes)
    {
        var limits = Options.Limits;
        return bytes <= limits.UpdateBytes
            && Bytes + bytes - (slot?.Bytes ?? 0) <= limits.Bytes
            && (slot != null || Slots.Count < limits.Keys);
    }

    public void MarkEligible()
    {
        foreach (var node in Slots.Values)
            node.Value.Eligible = true;
        Deadline = long.MaxValue;
    }
}
