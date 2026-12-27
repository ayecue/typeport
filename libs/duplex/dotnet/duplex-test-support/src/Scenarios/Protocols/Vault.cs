using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Vault.Provider;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.TestSupport;

using Client = Typeport.Duplex.TestSupport.Vault.Client;

internal sealed class VaultProtocol : ScenarioProtocol
{
    public override ProtocolBinding Binding => Vault.Provider.Vault.Binding;

    public override ScenarioPeer CreatePeer(
        Role role,
        Transport transport,
        ScenarioSettings settings,
        JsonArray receivedMessages
    ) =>
        role == Role.Client
            ? new AskerPeer(new Client.AskerChannel(transport, settings.CreateOptions()))
            : new ResponsePeer(
                new KeeperChannel(
                    transport,
                    new KeeperScenarioRouter(settings),
                    settings.CreateOptions()
                )
            );

    public override Message CreateMessage(string name, JsonNode? fields) =>
        name == "Reveal"
            ? new Reveal((string)fields!["name"]!)
            : throw new NotSupportedException($"no message {name}");

    public override void WriteSegment(
        FrameKind kind,
        string message,
        JsonNode value,
        BinaryWriter writer
    )
    {
        if ((kind, message) != (FrameKind.ResponseEnd, "Reveal"))
        {
            throw CreateMissingSegment(kind, message);
        }
        writer.WriteString((string)value!);
    }
}
