#nullable enable
using Typeport.Duplex.Internal.Scheduler;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class ScheduleTarget : IScheduledTransport
{
    public ScheduleTarget(
        Hub hub,
        IDriver driver,
        BatchSender sender,
        TransportPublisher? metrics,
        IOrderedStrategyFactory? orderedStrategy = null
    )
    {
        Writer = new TransportWriter(
            hub,
            driver,
            sender,
            new FlushSchedule(hub, this),
            metrics,
            orderedStrategy?.Create()
        );
        Work = new TransportWork(hub, this, driver, Writer, metrics);
    }

    public TransportWork Work { get; }

    public TransportWriter Writer { get; }

    public bool HasFlushRequest { get; set; }

    public int HandleWork(int limit) => Work.HandleWork(limit);

    public bool HasWork() => Work.HasWork();

    public void Flush() => Writer.Flush();

    public bool IsIdle() => Writer.IsIdle();
}
