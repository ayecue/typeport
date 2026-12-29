using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.IO.Stream.Tests.Support.Input;

internal sealed class ProgressRecorder(List<string> events) : UserRouter
{
    public override void HandleProgress(Progress message) => events.Add(message.Phase.ToString());
}
