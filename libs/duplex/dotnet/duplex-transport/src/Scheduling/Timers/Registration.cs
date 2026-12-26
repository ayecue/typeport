#nullable enable
using System;

namespace Typeport.Duplex.Internal.Scheduler;

internal sealed class TimerRegistration : IDisposable
{
    private readonly HubMailbox mailbox;
    private readonly Action task;

    public TimerRegistration(HubMailbox mailbox, long due, long? period, Action task)
    {
        this.mailbox = mailbox;
        Due = due;
        Period = period;
        this.task = task;
    }

    public long Due { get; private set; }

    public long? Period { get; }

    /// <summary>Skips missed intervals because consecutive health checks would find no activity in between.</summary>
    public Action Fire(long now)
    {
        if (Period != null)
        {
            var period = Math.Max(Period.Value, 1);
            var next = Due + period;
            Due = next > now ? next : now + period;
        }
        return task;
    }

    public void Dispose() => mailbox.RemoveTimer(this);
}
