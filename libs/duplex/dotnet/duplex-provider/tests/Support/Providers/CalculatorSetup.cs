using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public abstract class CalculatorSetup : TransportSetup
{
    private protected readonly List<string> logs = [];
    private protected readonly CalculatorChannel channel;

    private protected CalculatorSetup() => channel = CreateChannel(transport, logs);
}
