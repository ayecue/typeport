using System.Text.Json.Nodes;
using Typeport.Duplex.Internal.Frames;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.TestSupport;

/// <summary>Writes the frames of both roles with the provider's bindings, whose bytes are the same.</summary>
internal abstract class ScenarioProtocol
{
    public abstract ProtocolBinding Binding { get; }

    public ProtocolDefinition Definition => Binding.Definition;

    public static ScenarioProtocol Find(string name) =>
        name switch
        {
            "calculator" => new CalculatorProtocol(),
            "login" => new LoginProtocol(),
            "vault" => new VaultProtocol(),
            _ => throw new NotSupportedException($"no protocol {name}"),
        };

    public abstract ScenarioPeer CreatePeer(
        Role role,
        Transport transport,
        ScenarioSettings settings,
        JsonArray receivedMessages
    );

    public abstract Message CreateMessage(string name, JsonNode? fields);

    public abstract void WriteSegment(
        FrameKind kind,
        string message,
        JsonNode value,
        BinaryWriter writer
    );

    public virtual void WriteHandshake(FrameKind kind, JsonNode payload, BinaryWriter writer) =>
        throw new NotSupportedException($"{Definition.Channel} declares no payload of {kind}");

    public MessageType GetMessageType(string name) =>
        Definition.Messages.SelectMany(types => types).Single(type => type.Name == name);

    public uint GetFingerprint(VersionNumber version) =>
        version.Major == Definition.Version.Major
            ? Definition.GetVersion(version.Minor)?.Fingerprint ?? 0
            : 0;

    protected NotSupportedException CreateMissingSegment(FrameKind kind, string message) =>
        new($"{Definition.Channel} declares no {kind} of {message}");
}
