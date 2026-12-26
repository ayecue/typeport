using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public abstract class BudgetSetup
{
    private protected long timestamp;
    private protected readonly Hub hub;
    private protected readonly List<string> names = [];
    private protected readonly Transport transport;

    private protected BudgetSetup()
    {
        hub = new Hub(() => 0, () => timestamp);
        transport = SensorSetup.OpenSensor(hub, new MemoryDriver(), names);
    }
}
