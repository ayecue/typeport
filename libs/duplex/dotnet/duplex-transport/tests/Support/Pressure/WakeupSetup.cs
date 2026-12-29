using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal sealed class WakeupSetup
{
    internal const int FallbackMilliseconds = 10;

    internal readonly ControlledDriver driver = new();
    internal readonly List<string> names = [];
    internal readonly Hub hub;
    internal readonly WriteResumeScheduler wakeups;
    internal long now;
    internal bool hasCapacity = true;

    internal WakeupSetup()
    {
        hub = new Hub(() => now);
        wakeups = new WriteResumeScheduler(
            hub,
            driver,
            () => hasCapacity,
            () => names.Add("delivery")
        );
    }
}
