using System.Text.Json.Nodes;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.TestSupport;

internal static class ScenarioBatch
{
    private const int CoreOffset = 0;

    public static byte[] Encode(JsonObject value, Role from, ScenarioProtocol protocol)
    {
        if (value["bytes"] is JsonNode bytes)
        {
            return TestFrames.DecodeHex((string)bytes!);
        }
        var minor = value["minor"]?.GetValue<ushort>() ?? BinaryWriter.NewestMinor;
        var sender = value["from"] is JsonNode role
            ? Enum.Parse<Role>((string)role!, ignoreCase: true)
            : from;
        var batch = TestFrames.Encode(
            value["channel"]?.GetValue<uint>() ?? protocol.Definition.ChannelId,
            sender,
            value["connection"]!.GetValue<uint>(),
            (writer, encoder) =>
            {
                var frames = new ScenarioFrameWriter(writer, encoder, protocol, minor);
                foreach (var frame in value["frames"]!.AsArray())
                {
                    frames.Write(frame!.AsObject());
                }
            }
        );
        if (value["core"] is JsonNode core)
        {
            batch[CoreOffset] = core.GetValue<byte>();
        }
        return value["truncate"] is JsonNode length ? batch[..^length.GetValue<int>()] : batch;
    }

    public static string Describe(JsonObject value, Role from, ScenarioProtocol protocol) =>
        TestFrames.Decode(Encode(value, from, protocol)).ToString();
}
