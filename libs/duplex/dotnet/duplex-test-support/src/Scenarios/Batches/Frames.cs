using System.Text.Json.Nodes;
using Typeport.Duplex.Internal.Frames;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.TestSupport;

/// <summary>Writes exchange frames without the encoder of the core, which these scripts test.</summary>
internal sealed class ScenarioFrameWriter(
    BinaryWriter writer,
    FrameEncoder encoder,
    ScenarioProtocol protocol,
    ushort minor
)
{
    private readonly ScenarioControlWriter controls = new(encoder, protocol);

    public void Write(JsonObject frame)
    {
        var (name, value) = frame.Single();
        var fields = value as JsonObject ?? [];
        if (name == "Unknown")
        {
            TestFrames.WriteRawFrame(
                writer,
                encoder,
                fields["kind"]!.GetValue<uint>(),
                TestFrames.DecodeHex((string)fields["payload"]!)
            );
            return;
        }
        var kind = Enum.Parse<FrameKind>(name);
        switch (kind)
        {
            case FrameKind.Message:
                WriteMessage(fields);
                break;
            case FrameKind.Failure when fields["rejected"] is JsonNode code:
                encoder.WriteRejection(
                    GetId(fields),
                    Enum.Parse<ErrorCode>((string)code!),
                    ParseViolation(fields["violation"])
                );
                break;
            case FrameKind.Failure:
                WriteFrame(
                    kind,
                    body =>
                    {
                        body.WriteU32(GetId(fields));
                        body.WriteU32(FrameLayout.DeclaredFailure);
                        body.WriteRaw(EncodeSegment(kind, fields));
                    }
                );
                break;
            case FrameKind.ResponseEnd:
            case FrameKind.ResponseStart:
            case FrameKind.ResponseItem:
            case FrameKind.MessageItem:
            case FrameKind.MessageEnd:
                WriteFrame(
                    kind,
                    body =>
                    {
                        body.WriteU32(GetId(fields));
                        body.WriteRaw(EncodeSegment(kind, fields));
                    }
                );
                break;
            case FrameKind.ResponseItems:
            case FrameKind.MessageItems:
            {
                var itemKind =
                    kind == FrameKind.ResponseItems
                        ? FrameKind.ResponseItem
                        : FrameKind.MessageItem;
                var (messageName, itemsNode) = FindMessage(fields);
                var items = itemsNode!.AsArray();
                WriteFrame(
                    kind,
                    body =>
                    {
                        body.WriteU32(GetId(fields));
                        body.WriteByte((byte)(items.Count & 0xff));
                        body.WriteByte((byte)((items.Count >> 8) & 0xff));
                        foreach (var item in items)
                        {
                            var encoded = Encode(w =>
                                protocol.WriteSegment(itemKind, messageName, item!, w)
                            );
                            body.WriteLength(encoded.Length);
                            body.WriteRaw(encoded);
                        }
                    }
                );
                break;
            }
            case FrameKind.ResponseCredit:
            case FrameKind.MessageCredit:
                WriteFrame(
                    kind,
                    body =>
                    {
                        body.WriteU32(GetId(fields));
                        body.WriteU32(fields["count"]!.GetValue<uint>());
                    }
                );
                break;
            case FrameKind.Cancel:
                WriteFrame(kind, body => body.WriteU32(GetId(fields)));
                break;
            case FrameKind.Fragment:
                WriteFragment(fields);
                break;
            default:
                controls.Write(kind, fields);
                break;
        }
    }

    private static uint GetId(JsonObject fields) => fields["id"]!.GetValue<uint>();

    private static (string Name, JsonNode? Value) FindMessage(JsonObject fields)
    {
        var (name, value) = fields.Single(field => field.Key != "id");
        return (name, value);
    }

    private static Violation? ParseViolation(JsonNode? value) =>
        value == null
            ? null
            : new Violation(
                value["path"]!.AsArray().Select(position => position!.GetValue<uint>()).ToArray(),
                Enum.Parse<Requirement>((string)value["requirement"]!)
            );

    private void WriteMessage(JsonObject fields)
    {
        var id = fields["id"]?.GetValue<uint>();
        if (fields["body"] is JsonNode bytes)
        {
            encoder.WriteEncodedMessage(
                protocol.GetMessageType((string)fields["message"]!).Id,
                id,
                TestFrames.DecodeHex((string)bytes!)
            );
            return;
        }
        var (name, value) = FindMessage(fields);
        var message = protocol.CreateMessage(name, value);
        var type = message.GetMessageType();
        var operations = protocol.Binding.GetMessage(type);
        encoder.WriteEncodedMessage(type.Id, id, Encode(body => operations.Write(message, body)));
    }

    private void WriteFragment(JsonObject fields)
    {
        var frameWriter = new BinaryWriter();
        new ScenarioFrameWriter(frameWriter, new FrameEncoder(frameWriter), protocol, minor).Write(
            fields["of"]!.AsObject()
        );
        var frame = frameWriter.ToArray();
        var start = fields["from"]?.GetValue<int>() ?? 0;
        var end = fields["to"]?.GetValue<int>() ?? frame.Length;
        WriteFrame(
            FrameKind.Fragment,
            body =>
            {
                body.WriteBool(end == frame.Length);
                body.WriteRaw(frame[start..end]);
            }
        );
    }

    private void WriteFrame(FrameKind kind, Action<BinaryWriter> write) =>
        TestFrames.WriteRawFrame(writer, encoder, (uint)kind, Encode(write));

    private byte[] EncodeSegment(FrameKind kind, JsonObject fields)
    {
        if (fields["body"] is JsonNode bytes)
        {
            return TestFrames.DecodeHex((string)bytes!);
        }
        if (fields.Count == 1)
        {
            return [];
        }
        var (name, value) = FindMessage(fields);
        return Encode(body => protocol.WriteSegment(kind, name, value!, body));
    }

    private byte[] Encode(Action<BinaryWriter> write)
    {
        var body = new BinaryWriter { Minor = minor };
        write(body);
        return body.ToArray();
    }
}
