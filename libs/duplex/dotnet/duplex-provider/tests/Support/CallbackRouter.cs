using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class CallbackRouter : CalculatorRouter
{
    public Action? OnLog { get; set; }

    public override void HandleLog(Log message) => OnLog?.Invoke();
}
