#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Creates separate state for each transport that shares the options.</summary>
public interface ITransportObserverFactory
{
    /// <param name="gauges">Unavailable until the transport's constructor returns.</param>
    /// <param name="tracksCompletion">The transport calls <see cref="ITransportObserver.RecordCompleted"/>.</param>
    /// <param name="reportsFailures">The driver reports every failed write.</param>
    ITransportObserver Create(
        GaugeAccess<TransportOccupancy> gauges,
        bool tracksCompletion,
        bool reportsFailures
    );
}
