#nullable enable
using System;

namespace Typeport.Duplex.Internal.Network;

internal sealed class CapacityWait : IDisposable
{
    private readonly WriteResumeScheduler wakeups;

    public CapacityWait(
        WriteResumeScheduler wakeups,
        Action resume,
        Func<bool>? needsCapacity = null
    )
    {
        this.wakeups = wakeups;
        Resume = resume;
        NeedsCapacity = needsCapacity;
    }

    public Action Resume { get; }

    public Func<bool>? NeedsCapacity { get; }

    public long Turn { get; set; }

    public CapacityWait? Previous { get; set; }

    public CapacityWait? Next { get; set; }

    public void Schedule() => wakeups.Schedule(this);

    public void Dispose() => wakeups.Remove(this);
}
