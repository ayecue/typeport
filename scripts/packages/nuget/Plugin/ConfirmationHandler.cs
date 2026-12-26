using System.Threading.Tasks;
using Plugin.Calculator.Client;
using Typeport.Duplex;

namespace Plugin;

internal sealed class ConfirmationHandler : UserRouter
{
    public override ValueTask<bool> HandleConfirm(Confirm message, IRequestContext<bool> context) =>
        new(message.Question == "ready?");
}
