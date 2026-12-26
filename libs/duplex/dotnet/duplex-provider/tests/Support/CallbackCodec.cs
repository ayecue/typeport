using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

internal sealed class CallbackCodec : IPayloadCodec
{
    public int EncodedPayloads { get; private set; }

    public Action? OnEncode { get; set; }
    public Action? OnDecode { get; set; }

    public bool Supports(MessageType type) => true;

    public void EncodeMessage(MessageOperations operations, Message message, BinaryWriter frames)
    {
        operations.Write(message, frames);
        var callback = OnEncode;
        OnEncode = null;
        callback?.Invoke();
    }

    public Message DecodeMessage(MessageOperations operations, BinaryReader body)
    {
        var value = operations.Read(body);
        var callback = OnDecode;
        OnDecode = null;
        callback?.Invoke();
        return value;
    }

    public bool Supports(PayloadType type) => true;

    public void EncodePayload(PayloadOperations operations, object? value, BinaryWriter writer)
    {
        EncodedPayloads++;
        operations.Write(value, writer);
    }

    public object? DecodePayload(PayloadOperations operations, BinaryReader reader) =>
        operations.Read(reader);
}
