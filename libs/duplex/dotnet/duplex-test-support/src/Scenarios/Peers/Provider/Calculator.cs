using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.TestSupport;

internal sealed class CalculatorPeer(CalculatorChannel channel) : ScenarioPeer(channel)
{
    public override Message CreateNotification(string name, JsonNode? fields) =>
        name == "Progress"
            ? ScenarioProtocol.Find("calculator").CreateMessage(name, fields)
            : base.CreateNotification(name, fields);

    public override ScenarioCall StartCall(ScenarioOwner owner, string name, JsonNode? fields) =>
        name == "Confirm"
            ? new UnaryCall<bool>(
                cancellation =>
                    channel.ConfirmAsync(new Confirm((string)fields!["question"]!), cancellation),
                confirmation => ScenarioOutcome.DescribeResponse(confirmation)
            )
            : base.StartCall(owner, name, fields);
}
