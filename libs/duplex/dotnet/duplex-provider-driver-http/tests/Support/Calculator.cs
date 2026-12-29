using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Support;

internal sealed class Calculator : CalculatorRouter
{
    public CalculatorChannel? Channel { get; set; }

    public override async ValueTask<long> HandleAdd(Add message, IRequestContext<long> context)
    {
        var confirmed = await Channel!.ConfirmAsync(new Confirm("Add?"));
        return confirmed ? message.A + message.B : -1;
    }
}
