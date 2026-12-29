using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Support;

internal sealed class Confirmation : UserRouter
{
    public override ValueTask<bool> HandleConfirm(Confirm message, IRequestContext<bool> context) =>
        new(message.Question == "Add?");
}
