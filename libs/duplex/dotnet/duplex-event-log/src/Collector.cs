#nullable enable
using System.Diagnostics.CodeAnalysis;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Diagnostics.Events;

namespace Typeport.Duplex.Diagnostics.Events;

/// <summary>Creates a separate log for each transport whose <see cref="TransportOptions"/> contain it.</summary>
public sealed class EventLogCollector : IEventSinkFactory
{
    private readonly LogOptions options;

    public EventLogCollector(LogOptions? options = null) => this.options = options ?? new();

    IEventSink IEventSinkFactory.Create(OwnerAccess owner) => new EventLog(owner, options);
}

public static class EventLogExtensions
{
    /// <summary>
    /// Returns the only reader once. Returns false afterwards, and unless the options of the transport contain the
    /// collector.
    /// </summary>
    public static bool TryTakeLogReader(
        this IObservedTransport transport,
        [NotNullWhen(true)] out LogReader? reader
    )
    {
        reader = (transport.Events as EventLog)?.TakeReader();
        return reader != null;
    }
}
