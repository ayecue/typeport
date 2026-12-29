using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests.Exchange;

internal sealed class CallbackCodec : IPayloadCodec
{
    public Action? OnEncode { get; set; }

    /// <summary>Receives the name of each decoded message or payload.</summary>
    public Action<string>? OnDecode { get; set; }

    public bool Supports(PayloadType type) => true;

    public bool Supports(MessageType type) => true;

    public void EncodeMessage(MessageOperations operations, Message message, BinaryWriter writer) =>
        operations.Write(message, writer);

    public Message DecodeMessage(MessageOperations operations, BinaryReader reader)
    {
        var message = operations.Read(reader);
        OnDecode?.Invoke(operations.Type.Name);
        return message;
    }

    public void EncodePayload(PayloadOperations operations, object? value, BinaryWriter writer)
    {
        writer.WriteByte(42);
        operations.Write(value, writer);
        OnEncode?.Invoke();
    }

    public object? DecodePayload(PayloadOperations operations, BinaryReader reader)
    {
        if (reader.ReadByte() != 42)
            throw new InvalidOperationException();
        var value = operations.Read(reader);
        OnDecode?.Invoke(operations.Type.Name);
        return value;
    }
}
