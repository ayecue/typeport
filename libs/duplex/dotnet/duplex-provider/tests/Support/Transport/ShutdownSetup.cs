using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class ShutdownSetup
{
    internal const long FullBytes = 16 * 1024 * 1024;

    internal readonly ControlledDriver driver = new();
    internal readonly Hub hub = new(() => 0);
    internal readonly Transport transport;
    internal readonly CalculatorChannel channel;
    internal readonly List<string> names = [];

    internal ShutdownSetup()
    {
        transport = new Transport(hub, driver);
        channel = new CalculatorChannel(
            transport,
            new FixtureSetup.Logger([]),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        channel.OnClose += _ => names.Add("close");
        transport.OnShutdown += () => names.Add($"shutdown after {driver.SentBatches.Count}");
        hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.SentBatches.Clear();
    }
}
