#nullable enable
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex;

public sealed class BinaryPayloadCodec : IPayloadCodec
{
    public static readonly BinaryPayloadCodec Instance = new BinaryPayloadCodec();

    private BinaryPayloadCodec() { }

    public bool Supports(MessageType type) => true;

    public void EncodeMessage(MessageOperations operations, Message message, BinaryWriter frames) =>
        operations.Write(message, frames);

    public Message DecodeMessage(MessageOperations operations, BinaryReader body) =>
        operations.Read(body);

    public bool Supports(PayloadType type) => true;

    public void EncodePayload(PayloadOperations operations, object? value, BinaryWriter writer) =>
        operations.Write(value, writer);

    public object? DecodePayload(PayloadOperations operations, BinaryReader reader) =>
        operations.Read(reader);
}
