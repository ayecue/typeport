using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Provider.Strategy.Batch.Tests;

public abstract class SendSetup
{
    private protected readonly TrackingPair pair = new();
    private protected readonly TrackerChannel tracker;

    private protected SendSetup() => tracker = pair.CreateTracker(pair.Transports.Local);
}
