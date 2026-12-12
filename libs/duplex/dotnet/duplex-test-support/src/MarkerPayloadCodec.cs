using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;
using DecodeException = Typeport.Typecast.Binary.Errors.DecodeException;

namespace Typeport.Duplex.TestSupport;

internal sealed class MarkerPayloadCodec : IPayloadCodec
{
    public const byte Marker = 0xa5;

    public void EncodeMessage(Message message, BinaryWriter frames)
    {
        frames.WriteByte(Marker);
        BinaryPayloadCodec.Instance.EncodeMessage(message, frames);
    }

    public Message DecodeMessage(MessageType type, BinaryReader body)
    {
        if (body.ReadByte() != Marker)
        {
            throw new DecodeException("the payload has no marker");
        }
        return BinaryPayloadCodec.Instance.DecodeMessage(type, body);
    }
}
