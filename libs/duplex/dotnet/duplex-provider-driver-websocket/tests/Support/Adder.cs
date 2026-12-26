using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Provider.Driver.WebSocket.Tests.Support;

internal sealed class Adder : CalculatorRouter
{
    public override ValueTask<long> HandleAdd(Add message, IRequestContext<long> context) =>
        new(message.A + message.B);
}
