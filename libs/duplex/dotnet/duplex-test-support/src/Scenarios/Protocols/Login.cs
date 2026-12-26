using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Login.Provider;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.TestSupport;

using Client = Typeport.Duplex.TestSupport.Login.Client;

internal sealed class LoginProtocol : ScenarioProtocol
{
    public override ProtocolBinding Binding => Login.Provider.Login.Binding;

    public override ScenarioPeer CreatePeer(
        Role role,
        Transport transport,
        ScenarioSettings settings,
        JsonArray receivedMessages
    ) =>
        role == Role.Client
            ? new MemberPeer(
                new Client.MemberChannel(
                    transport,
                    new Client.Credentials(
                        (string)settings.Open!["user"]!,
                        (string)settings.Open["token"]!
                    ),
                    settings.CreateOptions()
                )
            )
            : new RespondingPeer(
                new ServiceChannel(
                    transport,
                    new ServiceHandlers(settings),
                    settings.CreateOptions()
                )
            );

    public override Message CreateMessage(string name, JsonNode? fields) =>
        name == "Whoami" ? new Whoami() : throw new NotSupportedException($"no message {name}");

    public override void WriteSegment(
        FrameKind kind,
        string message,
        JsonNode value,
        BinaryWriter writer
    )
    {
        if ((kind, message) != (FrameKind.ResponseEnd, "Whoami"))
        {
            throw CreateMissingSegment(kind, message);
        }
        writer.WriteString((string)value!);
    }

    public override void WriteHandshake(FrameKind kind, JsonNode payload, BinaryWriter writer)
    {
        switch (kind)
        {
            case FrameKind.Open:
                CredentialsCodec.Write(
                    writer,
                    new Credentials((string)payload["user"]!, (string)payload["token"]!)
                );
                break;
            case FrameKind.Ack:
                SessionCodec.Write(writer, new Session((string)payload["greeting"]!));
                break;
            case FrameKind.Refuse:
                DenialCodec.Write(writer, Enum.Parse<Denial>((string)payload!));
                break;
            default:
                base.WriteHandshake(kind, payload, writer);
                break;
        }
    }
}
