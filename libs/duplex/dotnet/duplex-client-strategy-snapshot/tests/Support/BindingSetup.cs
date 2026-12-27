using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Snapshot.Tests;

public abstract class BindingSetup
{
    private protected static readonly SnapshotLimits Limits = new(3, 240, 80);
    private protected static readonly SnapshotOptions Options = new(Limits, 100);

    private protected readonly TrackingPair pair = new();
    private protected readonly SnapshotStrategy strategy;

    private protected BindingSetup() =>
        strategy = pair.Transports.Local.RegisterStrategy(new SnapshotStrategy(Limits));

    private protected ObserverChannel Connect(bool skipValidation = false)
    {
        var observer = pair.CreateObserver(
            pair.Transports.Local,
            TrackingPair.CreateOptions(skipValidation)
        );
        pair.CreateTracker(pair.Transports.Remote);
        pair.Transports.Run();
        return observer;
    }
}
