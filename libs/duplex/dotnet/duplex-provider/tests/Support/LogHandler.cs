using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class LogHandler(Action<string> handle) : CalculatorRouter
{
    public override void HandleLog(Log message) => handle(message.Text);
}
