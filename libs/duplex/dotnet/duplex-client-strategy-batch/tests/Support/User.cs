using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Client.Strategy.Batch.Tests;

internal sealed class User : UserRouter
{
    public override ValueTask<bool> HandleConfirm(Confirm message, IRequestContext<bool> context) =>
        new(message.Question == "continue?");
}
