using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal abstract class ScenarioPeer(DuplexChannel channel)
{
    public DuplexChannel Channel { get; } = channel;

    public virtual JsonNode? Ack => null;

    public virtual JsonNode? Refusal => null;

    public virtual Message CreateNotification(string name, JsonNode? fields) =>
        throw new NotSupportedException($"the peer notifies of no {name}");

    public virtual ScenarioCall StartCall(ScenarioOwner owner, string name, JsonNode? fields) =>
        throw new NotSupportedException($"the peer requests no {name}");
}
