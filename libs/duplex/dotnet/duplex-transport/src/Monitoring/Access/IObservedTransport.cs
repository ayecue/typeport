#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Lets the package that created a recorder find it again.</summary>
public interface IObservedTransport
{
    ITransportObserver? Observer { get; }

    IEventSink? Events { get; }
}
