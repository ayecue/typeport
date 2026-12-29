using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Client.Strategy.Batch.Tests;

internal sealed class Calculator : CalculatorRouter
{
    public CalculatorChannel Channel { get; set; } = null!;

    public override async ValueTask<long> HandleAdd(Add message, IRequestContext<long> context)
    {
        var hasConfirmation = await Channel.ConfirmAsync(
            new Confirm("continue?"),
            context.Cancellation
        );
        return hasConfirmation ? message.A + message.B : 0;
    }
}
