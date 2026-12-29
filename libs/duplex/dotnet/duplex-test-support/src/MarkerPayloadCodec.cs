using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;
using DecodeException = Typeport.Typecast.Binary.Errors.DecodeException;

namespace Typeport.Duplex.TestSupport;

internal sealed class MarkerPayloadCodec : IPayloadCodec
{
    public const byte Marker = 0xa5;

    public string? UnsupportedName { get; init; }

    public Action? OnDecode { get; set; }

    public bool Supports(MessageType type) => type.Name != UnsupportedName;

    public void EncodeMessage(MessageOperations operations, Message message, BinaryWriter frames)
    {
        frames.WriteByte(Marker);
        operations.Write(message, frames);
    }

    public Message DecodeMessage(MessageOperations operations, BinaryReader body)
    {
        ReadMarker(body);
        return operations.Read(body);
    }

    public bool Supports(PayloadType type) => type.Name != UnsupportedName;

    public void EncodePayload(PayloadOperations operations, object? value, BinaryWriter writer)
    {
        writer.WriteByte(Marker);
        operations.Write(value, writer);
    }

    public object? DecodePayload(PayloadOperations operations, BinaryReader reader)
    {
        ReadMarker(reader);
        var value = operations.Read(reader);
        OnDecode?.Invoke();
        return value;
    }

    private static void ReadMarker(BinaryReader reader)
    {
        if (reader.ReadByte() != Marker)
        {
            throw new DecodeException("the payload has no marker");
        }
    }
}
