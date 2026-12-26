using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public abstract class AcceptanceSetup : TransportSetup
{
    private protected readonly CalculatorChannel channel;
    private protected readonly List<string> events = [];

    private protected AcceptanceSetup()
    {
        channel = CreateChannel(transport, []);
        channel.OnAck += _ => events.Add("ack");
        channel.OnEnd += reason => events.Add($"end:{reason}");
        channel.OnClose += reason => events.Add($"close:{reason}");
        hub.RunReadyWork();
        driver.ReadFrames();
    }

    private protected void PrepareAckFlush() => FillFlushBuffer(hub, transport, driver);
}
