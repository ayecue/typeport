#nullable enable
using System;

namespace Typeport.Duplex.Internal.Channel;

internal abstract class ExchangeEntry
{
    private readonly uint? timeout;
    private bool suspended;
    private uint timeoutBudget;

    protected ExchangeEntry(ExchangeStore store, MessageType type)
    {
        Store = store;
        Type = type;
        timeout = Descriptor.Timeout ?? store.Settings.Timeout;
    }

    public ExchangeStore Store { get; }
    public MessageType Type { get; }
    public ExchangeType Descriptor => Type.Exchange!;
    public uint Id { get; protected set; }
    public bool IsEnded { get; private set; }
    public bool IsRegistered { get; set; }
    public bool IsTiming => !suspended && !IsEnded;
    public long Deadline { get; set; }
    public long Sequence { get; set; }
    public abstract bool CanWrite { get; }
    public abstract bool IsWaitingForCredit { get; }
    public abstract void Expire();
    public abstract void Close(Exception error);

    protected void SetEnded()
    {
        IsEnded = true;
        Store.Unregister(this);
    }

    public void RecordActivity()
    {
        if (timeout == null || IsEnded)
            return;
        if (suspended)
            timeoutBudget = timeout.Value;
        else
            Store.Deadlines.Update(this, timeout.Value);
    }

    public void SuspendTimeout()
    {
        timeoutBudget = timeout.GetValueOrDefault();
        suspended = true;
        Store.Deadlines.Remove(this);
    }

    public void SuspendForCredit()
    {
        if (timeout == null || !IsTiming)
            return;
        // The application clock can grant credit or end the exchange.
        var now = Store.Hub.Now;
        if (!IsWaitingForCredit || !IsTiming)
            return;
        // A zero sequence means the schedule has no deadline for this entry.
        timeoutBudget = Sequence == 0 ? timeout.Value : (uint)Math.Max(0, Deadline - now);
        suspended = true;
        Store.Deadlines.Remove(this);
    }

    public void ResumeTimeout()
    {
        if (!suspended)
            return;
        suspended = false;
        if (timeout != null && !IsEnded)
            Store.Deadlines.Update(this, timeoutBudget);
    }
}
