#nullable enable
using Typeport.Duplex.Integration;
using Typeport.Duplex.Strategy;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal static class DeliveryEncoding
{
    public static byte[] Encode(
        MessageType type,
        Message message,
        SendDescription description,
        ChannelSettings settings,
        ushort minor,
        int limit
    ) =>
        BinaryWriter.EncodeBounded(
            limit,
            bytes =>
            {
                var frames = new FrameEncoder(bytes) { Minor = minor };
                frames.Validate(settings.Validates, description.BodyLimit);
                frames.WriteMessage(
                    description.MessageId,
                    null,
                    writer => settings.Codec.EncodeMessage(type, message, writer)
                );
            }
        ) ?? throw ChannelException.CreateRejection(ErrorCode.Overload);
}
