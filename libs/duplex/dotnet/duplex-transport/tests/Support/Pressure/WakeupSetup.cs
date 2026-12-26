using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public abstract class WakeupSetup
{
    private protected const int FallbackMilliseconds = 10;

    private protected readonly ControlledDriver driver = new();
    private protected readonly List<string> names = [];
    private protected readonly Hub hub;
    private protected readonly WriteWakeups wakeups;
    private protected long now;
    private protected bool hasCapacity = true;

    private protected WakeupSetup()
    {
        hub = new Hub(() => now);
        wakeups = new WriteWakeups(hub, driver, () => hasCapacity, () => names.Add("delivery"));
    }
}
