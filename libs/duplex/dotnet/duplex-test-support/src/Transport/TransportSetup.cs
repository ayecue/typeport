using System.Diagnostics;

namespace Typeport.Duplex.TestSupport;

public abstract class TransportSetup
{
    private protected readonly Hub hub;
    private protected readonly QueuingDriver driver = new();
    private protected readonly Transport transport;
    private protected long now;

    private protected TransportSetup(TransportOptions? options = null)
    {
        hub = CreateHub(() => now);
        transport = new Transport(hub, driver, options: options);
    }

    // Both protocol timers and dispatch deadlines can split a scripted batch.
    internal static Hub CreateHub(Func<long> milliseconds) =>
        new(milliseconds, () => milliseconds() * Stopwatch.Frequency / 1000);
}
