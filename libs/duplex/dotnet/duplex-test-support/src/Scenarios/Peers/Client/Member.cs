using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Login.Client;

namespace Typeport.Duplex.TestSupport;

internal sealed class MemberPeer(MemberChannel channel) : ScenarioPeer(channel)
{
    public override JsonNode? Ack =>
        channel.Ack is { } session ? new JsonObject { ["greeting"] = session.Greeting } : null;

    public override JsonNode? Refusal => channel.Denial?.ToString();

    public override ScenarioCall StartCall(ScenarioOwner owner, string name, JsonNode? fields) =>
        name == "Whoami"
            ? new UnaryCall<string>(
                cancellation => channel.WhoamiAsync(new Whoami(), cancellation),
                user => ScenarioOutcome.DescribeResponse(user)
            )
            : base.StartCall(owner, name, fields);
}
