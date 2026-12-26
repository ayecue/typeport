#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex;

/// <summary>Immutable, so the transports of one server can share it. Each still records separately.</summary>
public sealed class TransportOptions
{
    public TransportOptions(
        ITransportObserverFactory? observer = null,
        IEventSinkFactory? events = null
    )
    {
        Observer = observer;
        Events = events;
    }

    /// <summary>Null records no metrics. <c>Typeport.Duplex.Metrics.Transport</c> supplies a collector.</summary>
    public ITransportObserverFactory? Observer { get; }

    /// <summary>Null records no events. <c>Typeport.Duplex.EventLog</c> supplies a log.</summary>
    public IEventSinkFactory? Events { get; }
}
