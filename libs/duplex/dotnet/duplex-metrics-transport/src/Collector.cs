#nullable enable
using System.Diagnostics.CodeAnalysis;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Diagnostics.Network;

namespace Typeport.Duplex.Diagnostics.Network;

/// <summary>
/// Collects the metrics of each transport whose <see cref="TransportOptions"/> contain it. Stateless, so any number of
/// transports can share it.
/// </summary>
public sealed class TransportMetricsCollector : ITransportObserverFactory
{
    private TransportMetricsCollector() { }

    public static TransportMetricsCollector Instance { get; } = new();

    ITransportObserver ITransportObserverFactory.Create(
        GaugeAccess<TransportOccupancy> gauges,
        bool tracksCompletion,
        bool reportsFailures
    ) => new TransportRecorder(gauges, tracksCompletion, reportsFailures);
}

public static class TransportMetricsExtensions
{
    /// <summary>Returns false unless the options of the transport contain the collector.</summary>
    public static bool TryGetMetrics(
        this IObservedTransport transport,
        [NotNullWhen(true)] out TransportMetricsReader? reader
    )
    {
        reader = (transport.Observer as TransportRecorder)?.Reader;
        return reader != null;
    }
}
