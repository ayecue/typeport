#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Network;

/// <summary>Exists only if the options select an observer or an event sink.</summary>
internal sealed class TransportMonitor
{
    private readonly Hub hub;
    private readonly IGaugeSource<TransportOccupancy> source;
    private readonly OwnerAccess access;

    private TransportMonitor(
        IGaugeSource<TransportOccupancy> source,
        Hub hub,
        TransportOptions options,
        bool tracksCompletion,
        bool reportsFailures
    )
    {
        this.hub = hub;
        this.source = source;
        var gauges = new GaugeAccess<TransportOccupancy>(source, hub);
        access = gauges.Owner;
        using var scope = new ObservationScope(hub);
        if (options.Observer != null)
            Metrics = new TransportPublisher(
                hub,
                options.Observer.Create(gauges, tracksCompletion, reportsFailures)
            );
        Events = options.Events?.Create(access);
    }

    public TransportPublisher? Metrics { get; }

    public IEventSink? Events { get; }

    public static TransportMonitor? Create(
        IGaugeSource<TransportOccupancy> source,
        Hub hub,
        TransportOptions? options,
        bool tracksCompletion,
        bool reportsFailures
    ) =>
        options == null || (options.Observer == null && options.Events == null)
            ? null
            : new TransportMonitor(source, hub, options, tracksCompletion, reportsFailures);

    /// <summary>Requires the state before the cleanup.</summary>
    public void BeginEnd(ErrorCode reason, FailureCategory? failure)
    {
        Metrics?.BeginEnd(reason, failure, source.ReadGauges(true));
        if (Events == null)
            return;
        using var scope = new ObservationScope(hub);
        Events.BeginEnd(reason, failure);
    }

    public void FinishEnd()
    {
        Metrics?.FinishEnd();
        if (Events != null)
        {
            using var scope = new ObservationScope(hub);
            Events.FinishEnd();
        }
        access.Finish();
    }
}
