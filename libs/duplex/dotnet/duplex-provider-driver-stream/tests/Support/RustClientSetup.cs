using System.Collections.Concurrent;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Support;

internal static class RustClientSetup
{
    internal sealed class Responder(
        Hub hub,
        BlockingCollection<string> logTexts,
        Func<CalculatorChannel> channel
    ) : CalculatorRouter
    {
        public override void HandleLog(Log message)
        {
            logTexts.Add(message.Text);
            var calculator = channel();
            calculator.Send(new Progress(Phase.Active, null, [], new Dictionary<string, uint>()));

            hub.Post(() => calculator.Close());
        }
    }
}
