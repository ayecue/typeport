using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Batch.Tests;

public abstract class SendSetup
{
    private protected readonly TrackingPair pair = new();
    private protected readonly ObserverChannel observer;

    private protected SendSetup() => observer = pair.CreateObserver(pair.Transports.Local);
}
