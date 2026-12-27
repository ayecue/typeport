using Typeport.Duplex.Provider.Strategy.Snapshot;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Client;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using Position = Typeport.Duplex.TestSupport.Tracking.Client.Position;
using Status = Typeport.Duplex.TestSupport.Tracking.Provider.Status;

namespace Typeport.Duplex.Client.Strategy.Snapshot.Tests;

public abstract class MixedRoleSetup
{
    private protected const uint Key = 7;
    private protected static readonly SnapshotLimits Limits = new(3, 240, 80);

    private protected readonly TrackingPair pair = new();
    private protected readonly SnapshotStrategy strategy;
    private protected readonly ObserverChannel observer;
    private protected readonly TrackerChannel tracker;

    private protected MixedRoleSetup()
    {
        var transports = pair.Transports;
        strategy = transports.Local.RegisterStrategy(new SnapshotStrategy(Limits));
        observer = pair.CreateObserver(transports.Local);
        tracker = pair.CreateTracker(transports.Local);
        pair.CreateObserver(transports.Remote);
        pair.CreateTracker(transports.Remote);
        transports.Run();
        Assert.NotNull(observer.Connection);
        Assert.NotNull(tracker.Connection);
    }

    private protected ClientSnapshotBinding<Position> BindPosition(
        int maxAge = 100,
        int? interval = null
    ) =>
        ClientSnapshotBinder.Bind<Position>(
            observer,
            Position.MessageType,
            new SnapshotOptions(Limits, maxAge, interval)
        );

    private protected ProviderSnapshotBinding<Status> BindStatus(
        int maxAge = 100,
        int? interval = null
    ) =>
        ProviderSnapshotBinder.Bind<Status>(
            tracker,
            Status.MessageType,
            new SnapshotOptions(Limits, maxAge, interval)
        );
}
