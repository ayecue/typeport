using System.Collections.Concurrent;
using System.Diagnostics;
using System.Net;
using Typeport.Duplex.TestSupport.Calculator;

namespace Typeport.Duplex.Driver.Stream.Tests.Support;

internal static class RustClientSetup
{
    internal static readonly TimeSpan WaitLimit = TimeSpan.FromMinutes(5);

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
