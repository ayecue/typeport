using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests;

internal sealed class ReentrantSink : IEventSinkFactory, IEventSink
{
    public Action? Reenter { get; set; }

    public IEventSink Create(OwnerAccess owner) => this;

    public IRouteEventSink CreateRoute(uint channel, Role role) =>
        throw new NotSupportedException();

    public void BeginEnd(ErrorCode reason, FailureCategory? failure) => Reenter?.Invoke();

    public void FinishEnd() { }
}
