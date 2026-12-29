#nullable enable
using System;

namespace Typeport.Duplex.Strategy;

public static class Snapshot
{
    public static Proposal Propose(Update update)
    {
        var expires = update.Now + update.MaxAge;
        if (update.Previous is PendingUpdate previous)
            return Proposal.Replace(previous.Handle, expires);
        var deadline = update.Deadline;
        if (update.Interval is int interval)
            deadline = Math.Min(deadline, update.Now + interval);
        return Proposal.Insert(deadline, expires);
    }
}
