using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal sealed class BudgetSetup
{
    internal long timestamp;
    internal readonly Hub hub;
    internal readonly List<string> names = [];
    internal readonly Transport transport;

    internal BudgetSetup()
    {
        hub = new Hub(() => 0, () => timestamp);
        transport = SensorSetup.OpenSensor(hub, new MemoryDriver(), names);
    }
}
