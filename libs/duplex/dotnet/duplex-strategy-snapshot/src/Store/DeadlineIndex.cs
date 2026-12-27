#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Internal.Snapshots;

/// <summary>
/// Each slot in a partial flush has a leaf. Internal nodes store the earlier
/// of their two children, so changes affect only one path to the root.
/// </summary>
internal sealed class DeadlineIndex
{
    private readonly long[] times;
    private readonly Stack<int> available = new();
    private int eligible;

    public DeadlineIndex(LinkedList<Slot> slots)
    {
        var first = 1;
        while (first <= slots.Count)
            first = checked(first * 2);
        times = new long[checked(first * 2)];
        var leaf = first;
        foreach (var slot in slots)
        {
            slot.Leaf = leaf;
            times[leaf++] = slot.Deadline;
            if (slot.Eligible)
                eligible++;
        }
        for (; leaf < times.Length; leaf++)
        {
            available.Push(leaf);
            times[leaf] = long.MaxValue;
        }
        for (var i = first - 1; i > 0; i--)
            times[i] = Math.Min(times[2 * i], times[2 * i + 1]);
    }

    public long Earliest => times[1];
    public bool IsReady => eligible > 0;

    public bool TryInsert(Slot slot)
    {
        if (available.Count == 0)
            return false;
        slot.Leaf = available.Pop();
        Update(slot.Leaf, slot.Deadline);
        return true;
    }

    public void RemoveEligible(Slot slot)
    {
        Update(slot.Leaf, long.MaxValue);
        available.Push(slot.Leaf);
        eligible--;
    }

    public void Update(int index, long deadline)
    {
        while (times[index] != deadline)
        {
            times[index] = deadline;
            index /= 2;
            if (index == 0)
                break;
            deadline = Math.Min(times[2 * index], times[2 * index + 1]);
        }
    }
}
