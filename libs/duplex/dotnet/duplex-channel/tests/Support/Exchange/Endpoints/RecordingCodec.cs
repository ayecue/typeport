using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests.Exchange;

internal sealed class RecordingCodec : IPayloadCodec
{
    public List<PayloadOperations> Operations { get; } = [];
    public Action? OnEncode { get; set; }

    public bool Supports(PayloadType type) => true;

    public bool Supports(MessageType type) => true;

    public void EncodeMessage(MessageOperations operations, Message message, BinaryWriter writer) =>
        operations.Write(message, writer);

    public Message DecodeMessage(MessageOperations operations, BinaryReader reader) =>
        operations.Read(reader);

    public void EncodePayload(PayloadOperations operations, object? value, BinaryWriter writer)
    {
        Operations.Add(operations);
        operations.Write(value, writer);
        OnEncode?.Invoke();
    }

    public object? DecodePayload(PayloadOperations operations, BinaryReader reader) =>
        operations.Read(reader);
}
