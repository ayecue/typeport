using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests;

public abstract class ShutdownSetup
{
    private protected const long FullBytes = 16 * 1024 * 1024;

    private protected readonly ControlledDriver driver = new();
    private protected readonly Hub hub = new(() => 0);
    private protected readonly Transport transport;
    private protected readonly CalculatorChannel channel;
    private protected readonly List<string> names = [];

    private protected ShutdownSetup()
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
