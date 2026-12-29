#nullable enable

namespace Typeport.Duplex.Internal.Network;

internal sealed class FlushSchedule
{
    private readonly Hub hub;
    private readonly ScheduleTarget target;
    private bool prompt;

    public FlushSchedule(Hub hub, ScheduleTarget target)
    {
        this.hub = hub;
        this.target = target;
    }

    public void Schedule()
    {
        if (!target.HasFlushRequest)
            hub.HandleWrite(target);
    }

    public bool RequestPrompt()
    {
        if (prompt || target.IsIdle())
            return false;
        prompt = true;
        return true;
    }

    public void BeginTurn() => prompt = false;
}
