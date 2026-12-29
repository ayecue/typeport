#nullable enable
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex;

/// <summary>Frames use duplex's binary layout with any codec.</summary>
public interface IPayloadCodec
{
    bool Supports(MessageType type);

    void EncodeMessage(MessageOperations operations, Message message, BinaryWriter frames);

    Message DecodeMessage(MessageOperations operations, BinaryReader body);

    bool Supports(PayloadType type);

    void EncodePayload(PayloadOperations operations, object? value, BinaryWriter writer);

    object? DecodePayload(PayloadOperations operations, BinaryReader reader);
}
