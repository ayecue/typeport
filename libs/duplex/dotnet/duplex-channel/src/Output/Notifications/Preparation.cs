#nullable enable
using System;
using Typeport.Duplex.Strategy;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

// User codecs can synchronously send, receive, or close on this transport.
internal sealed class NotificationPreparation
{
    private readonly ChannelCodec codec;
    private readonly ChannelSettings settings;

    public NotificationPreparation(ChannelSettings settings)
    {
        codec = settings.Codec;
        this.settings = settings;
    }

    public byte[] Encode(
        MessageType type,
        SendDescription description,
        Message message,
        ushort minor
    )
    {
        var writer = new BinaryWriter { Minor = minor };
        writer.Validate(settings.Validates);
        try
        {
            codec.EncodeMessage(type, message, writer);
            if (writer.Size > description.BodyLimit)
                throw ChannelException.CreateInvalid(
                    new Violation(Array.Empty<uint>(), Requirement.Limit)
                );
        }
        catch (Exception error)
        {
            var exception = ChannelException.ConvertError(error);
            if (exception == error)
                throw;
            throw exception;
        }
        return writer.ToArray();
    }

    /// <summary>Returns null if the session ends while the codec reads the notification.</summary>
    public byte[]? ConvertToMinor(
        ChannelLifecycle sessions,
        ActiveSession session,
        QueuedMessage queuedMessage,
        ushort localMinor
    )
    {
        var reader = new BinaryReader(queuedMessage.Body) { Minor = localMinor };
        var message = codec.DecodeMessage(queuedMessage.Type, reader);
        reader.VerifyEnd();
        return sessions.IsCurrent(session)
            ? Encode(queuedMessage.Type, queuedMessage.Description, message, session.Protocol.Minor)
            : null;
    }
}
