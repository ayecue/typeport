using System.Text.Json.Nodes;
using Typeport.Duplex.Internal.Frames;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.TestSupport;

internal sealed class ScenarioControlWriter(FrameEncoder encoder, ScenarioProtocol protocol)
{
    private static readonly VersionNumber Core = new(2, 0);

    public void Write(FrameKind kind, JsonObject fields)
    {
        var control = new Control(kind);
        switch (kind)
        {
            case FrameKind.Listen:
            case FrameKind.Ping:
            case FrameKind.Pong:
                break;
            case FrameKind.Close:
                control.Reason = ParseReason(fields);
                break;
            case FrameKind.Open:
                SetSelection(control, fields);
                control.Fingerprint = GetFingerprint(control, fields);
                break;
            case FrameKind.Ack:
                SetSelection(control, fields);
                control.Fingerprint = GetFingerprint(control, fields);
                control.Connection = fields["connection"]!.GetValue<uint>();
                control.Deprecation = (string?)fields["deprecation"];
                break;
            case FrameKind.Refuse:
                SetSelection(control, fields);
                control.Reason = ParseReason(fields);
                control.Majors =
                    fields["majors"]?.AsArray().Select(major => major!.GetValue<ushort>()).ToArray()
                    ?? [protocol.Definition.Version.Major];
                break;
            default:
                throw new NotSupportedException($"the C# runner writes no {kind} frames");
        }
        encoder.WriteControl(control);
    }

    private static ErrorCode ParseReason(JsonObject fields) =>
        Enum.Parse<ErrorCode>((string)fields["reason"]!);

    private static VersionNumber ParseVersion(JsonNode? text, VersionNumber fallback)
    {
        if (text == null)
        {
            return fallback;
        }
        var parts = ((string)text!).Split('.');
        return new VersionNumber(ushort.Parse(parts[0]), ushort.Parse(parts[1]));
    }

    private void SetSelection(Control control, JsonObject fields)
    {
        control.Id = fields["id"]!.GetValue<uint>();
        control.Core = ParseVersion(fields["core"], Core);
        control.Protocol = ParseVersion(fields["protocol"], protocol.Definition.Version);
        control.Payload = EncodePayload(control.Kind, fields);
    }

    private uint GetFingerprint(Control control, JsonObject fields) =>
        fields["fingerprint"]?.GetValue<uint>() ?? protocol.GetFingerprint(control.Protocol);

    private byte[] EncodePayload(FrameKind kind, JsonObject fields)
    {
        if (fields["payloadBytes"] is JsonNode bytes)
        {
            return TestFrames.DecodeHex((string)bytes!);
        }
        if (fields["payload"] is not JsonNode payload)
        {
            return [];
        }
        var writer = new BinaryWriter();
        protocol.WriteHandshake(kind, payload, writer);
        return writer.ToArray();
    }
}
