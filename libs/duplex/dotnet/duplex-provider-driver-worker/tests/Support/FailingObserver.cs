using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Provider.Driver.Worker.Tests;

internal sealed class FailingObserver(IdleChild child) : ITransportObserverFactory
{
    public ITransportObserver Create(
        GaugeAccess<TransportOccupancy> gauges,
        bool tracksCompletion,
        bool reportsFailures
    )
    {
        Assert.True(tracksCompletion);
        Assert.True(reportsFailures);
        child.Capture();
        throw new InvalidOperationException("Observer creation failed.");
    }
}
