using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Tests;

public abstract class SessionSetup
{
    private protected readonly TrackingPair pair = new();
    private protected readonly SingleValue strategy;
    private protected readonly ObserverChannel observer;

    private protected SessionSetup()
    {
        strategy = pair.Transports.Local.RegisterStrategy(new SingleValue());
        observer = pair.CreateObserver(pair.Transports.Local);
        Assert.Throws<ChannelException>(() => observer.GetSession());
        pair.CreateTracker(pair.Transports.Remote);
        pair.Transports.Run();
    }

    private protected ObserverChannel Reconnect()
    {
        observer.Close();
        pair.Transports.Run();
        var next = pair.CreateObserver(pair.Transports.Local);
        pair.Transports.Run();
        return next;
    }
}
