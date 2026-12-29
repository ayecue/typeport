using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Provider.Strategy.Tests;

public abstract class SessionSetup
{
    private protected readonly TrackingPair pair = new();
    private protected readonly SingleValue strategy;
    private protected readonly TrackerChannel tracker;
    private readonly TestSupport.Tracking.Client.ObserverChannel remote;

    private protected SessionSetup()
    {
        strategy = pair.Transports.Local.RegisterStrategy(new SingleValue());
        tracker = pair.CreateTracker(pair.Transports.Local);
        Assert.Throws<ChannelException>(() => tracker.GetSession());
        remote = pair.CreateObserver(pair.Transports.Remote);
        pair.Transports.Run();
    }

    private protected TrackerChannel Reconnect()
    {
        remote.Close();
        pair.Transports.Run();
        pair.CreateObserver(pair.Transports.Remote);
        pair.Transports.Run();
        return tracker;
    }
}
