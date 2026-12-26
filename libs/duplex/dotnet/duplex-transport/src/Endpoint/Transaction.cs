#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Publish session state between storage commit and scheduling a flush.</summary>
public readonly ref struct FrameTransaction
{
    private readonly EndpointRoute route;
    private readonly long number;
    private readonly FrameEncoder target;

    internal FrameTransaction(
        EndpointRoute route,
        long number,
        FrameEncoder scratch,
        FrameEncoder target
    )
    {
        this.route = route;
        this.number = number;
        this.target = target;
        Encoder = scratch;
    }

    public FrameEncoder Encoder { get; }

    public void CommitStorage()
    {
        route.VerifyFrame(number);
        Encoder.CopyTo(target);
        route.CommitFrame(number);
    }

    public void AcceptBuilder()
    {
        route.VerifyFrame(number);
        route.AcceptBuilder();
    }

    public void ScheduleFlush() => route.ScheduleFlush();

    public void Commit()
    {
        CommitStorage();
        ScheduleFlush();
    }

    public void Dispose() => route.CancelFrame(number);
}
