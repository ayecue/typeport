using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Client.Driver.Worker.Tests.Support;

internal sealed class SinkFactoryProbe : IEventSinkFactory
{
    public List<SinkProbe> Instances { get; } = new();

    public IEventSink Create(OwnerAccess owner)
    {
        var sink = new SinkProbe();
        Instances.Add(sink);
        return sink;
    }
}

internal sealed class SinkProbe : IEventSink
{
    public IRouteEventSink CreateRoute(uint channel, Role role) =>
        throw new NotSupportedException();

    public void BeginEnd(ErrorCode reason, FailureCategory? failure) { }

    public void FinishEnd() { }
}
