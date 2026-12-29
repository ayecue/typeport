#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class DeadlineSchedule
{
    private readonly Hub hub;
    private readonly SortedSet<ExchangeEntry> entries = new(
        Comparer<ExchangeEntry>.Create(Compare)
    );
    private IDisposable? timer;
    private long? scheduledDeadline;
    private long revision;
    private long sequence;
    private bool expiring;

    public DeadlineSchedule(Hub hub) => this.hub = hub;

    private static int Compare(ExchangeEntry left, ExchangeEntry right)
    {
        var order = left.Deadline.CompareTo(right.Deadline);
        return order == 0 ? left.Sequence.CompareTo(right.Sequence) : order;
    }

    public void Update(ExchangeEntry entry, uint timeout)
    {
        var before = entry.Sequence;
        var now = hub.Now;
        if (!entry.Store.IsWritable || entry.Sequence != before || !entry.IsTiming)
            return;
        var due = now + timeout;
        if (entry.Sequence != 0 && entry.Deadline == due)
            return;
        if (entry.Sequence != 0)
            entries.Remove(entry);
        entry.Deadline = due;
        entry.Sequence = ++sequence;
        entries.Add(entry);
        Schedule();
    }

    public void Remove(ExchangeEntry entry)
    {
        if (entry.Sequence == 0)
            return;
        entries.Remove(entry);
        entry.Sequence = 0;
        Schedule();
    }

    public void Clear()
    {
        entries.Clear();
        Cancel();
    }

    private void Cancel()
    {
        revision++;
        timer?.Dispose();
        timer = null;
        scheduledDeadline = null;
    }

    private void Schedule()
    {
        if (expiring || scheduledDeadline == entries.Min?.Deadline)
            return;
        Cancel();
        if (entries.Min is not ExchangeEntry entry)
            return;
        var registration = revision;
        var due = entry.Deadline;
        scheduledDeadline = due;
        var next = hub.Schedule(Math.Max(0, due - hub.Now), () => Expire(registration));
        if (registration == revision)
            timer = next;
        else
            next.Dispose();
    }

    private void Expire(long registration)
    {
        if (revision != registration)
            return;
        scheduledDeadline = null;
        timer = null;
        expiring = true;
        try
        {
            var now = hub.Now;
            while (entries.Min is ExchangeEntry entry && entry.Deadline <= now)
            {
                Remove(entry);
                entry.Expire();
            }
        }
        finally
        {
            expiring = false;
            Schedule();
        }
    }
}
