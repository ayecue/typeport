#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>
/// Receives the events of one transport and its channels on the hub's owner. Every method must be a bounded local
/// update that neither throws, runs application code nor uses the hub.
/// </summary>
public interface IEventSink
{
    IRouteEventSink CreateRoute(uint channel, Role role);

    void BeginEnd(ErrorCode reason, FailureCategory? failure);

    /// <summary>The last event. Follows those of the cleanup.</summary>
    void FinishEnd();
}
