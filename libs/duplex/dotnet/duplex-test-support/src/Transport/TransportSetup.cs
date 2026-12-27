using System.Diagnostics;

namespace Typeport.Duplex.TestSupport;

public abstract class TransportSetup
{
    internal readonly Hub hub;
    internal readonly QueuingDriver driver = new();
    internal readonly Transport transport;
    internal long now;

    private protected TransportSetup(TransportOptions? options = null)
    {
        hub = CreateHub(() => now);
        transport = new Transport(hub, driver, options: options);
    }

    // Both protocol timers and dispatch deadlines can split a scripted batch.
    internal static Hub CreateHub(Func<long> milliseconds) =>
        new(milliseconds, () => milliseconds() * Stopwatch.Frequency / 1000);
}
