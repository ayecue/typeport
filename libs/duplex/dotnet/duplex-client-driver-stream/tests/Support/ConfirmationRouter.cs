using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Client.Driver.Stream.Tests.Support;

internal sealed class ConfirmationRouter : UserRouter
{
    internal TaskCompletionSource<string> Question { get; } =
        new(TaskCreationOptions.RunContinuationsAsynchronously);
    internal TaskCompletionSource<bool> Confirmation { get; } =
        new(TaskCreationOptions.RunContinuationsAsynchronously);

    public override ValueTask<bool> HandleConfirm(Confirm message, IRequestContext<bool> context)
    {
        Question.SetResult(message.Question);
        return new ValueTask<bool>(Confirmation.Task);
    }
}
