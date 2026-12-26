using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests;

public abstract class DrainSetup : TransportSetup
{
    private protected readonly CalculatorChannel channel;
    private protected readonly List<string> events = [];
    private protected readonly CallbackRouter router = new();
    private protected readonly Progress next = FixtureSetup.CreateProgress(new("NEXT"));

    private protected DrainSetup()
    {
        channel = new CalculatorChannel(
            transport,
            router,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        channel.OnAck += _ => events.Add("ack");
        channel.OnEnd += _ =>
        {
            events.Add("end");
            channel.Send(next);
        };
        hub.RunReadyWork();
        driver.ReadFrames();
    }
}
