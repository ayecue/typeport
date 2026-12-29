using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class Responder : CalculatorRouter
{
    public CalculatorChannel? Channel { get; set; }

    public int LogCount { get; private set; }

    public override void HandleLog(Log message)
    {
        LogCount++;
        Channel!.Send(FixtureSetup.CreateProgress(default));
    }
}
