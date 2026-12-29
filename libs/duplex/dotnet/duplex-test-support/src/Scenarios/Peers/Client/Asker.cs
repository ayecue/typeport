using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Vault.Client;

namespace Typeport.Duplex.TestSupport;

internal sealed class AskerPeer(AskerChannel channel) : ScenarioPeer(channel)
{
    public override ScenarioCall StartCall(ScenarioOwner owner, string name, JsonNode? fields) =>
        name == "Reveal"
            ? new UnaryCall<string>(
                cancellation =>
                    channel.RevealAsync(new Reveal((string)fields!["name"]!), cancellation),
                secret => ScenarioOutcome.DescribeResponse(secret)
            )
            : base.StartCall(owner, name, fields);
}
