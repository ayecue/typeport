using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public abstract class CodecReentrySetup : TransportSetup
{
    private protected readonly CallbackCodec codec = new();
    private protected readonly CalculatorChannel channel;
    private protected readonly List<string> logs = [];
    private protected readonly Progress outer = FixtureSetup.CreateProgress(new("outer"));
    private protected readonly Progress inner = FixtureSetup.CreateProgress(new("inner"));

    private protected CodecReentrySetup()
    {
        channel = CreateChannel(transport, logs, codec);
        hub.RunReadyWork();
        driver.ReadFrames();
    }
}
