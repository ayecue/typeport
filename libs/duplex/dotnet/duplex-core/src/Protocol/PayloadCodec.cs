#nullable enable
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Write;

namespace Typeport.Duplex;

/// <summary>Frames use duplex's binary layout with any codec.</summary>
public interface IPayloadCodec
{
    void EncodeMessage(Message message, BinaryWriter frames);

    Message DecodeMessage(MessageType type, BinaryReader body);
}

public sealed class BinaryPayloadCodec : IPayloadCodec
{
    public static readonly BinaryPayloadCodec Instance = new BinaryPayloadCodec();

    private BinaryPayloadCodec() { }

    public void EncodeMessage(Message message, BinaryWriter frames) =>
        message.GetMessageType().Write(message, frames);

    public Message DecodeMessage(MessageType type, BinaryReader body) => type.Read(body);
}
