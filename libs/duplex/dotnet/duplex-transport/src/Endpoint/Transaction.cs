#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Publish session state between storage commit and scheduling a flush.</summary>
public readonly ref struct FrameTransaction
{
    private readonly EndpointRoute route;
    private readonly long number;

    internal FrameTransaction(EndpointRoute route, long number, OutboxEncoder scratch)
    {
        this.route = route;
        this.number = number;
        Encoder = scratch;
    }

    public OutboxEncoder Encoder { get; }

    public void CommitStorage()
    {
        route.VerifyFrame(number);
        if (Encoder.PendingItem is PendingStreamItem item)
            route.CommitStreamItem(number, item.Kind, item.Id, Encoder.Buffer, item.Length);
        else
            route.CommitFrame(number, Encoder);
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
