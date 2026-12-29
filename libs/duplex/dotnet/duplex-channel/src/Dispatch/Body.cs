#nullable enable
using System;
using Typeport.Typedef.Core.Validation;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class BodyReader
{
    private readonly ChannelSettings settings;

    public BodyReader(ChannelSettings settings) => this.settings = settings;

    public Message Read(MessageType type, BinaryReader body) => Read(settings.Codec, type, body);

    public Message Read(ChannelCodec codec, MessageType type, BinaryReader body)
    {
        if (settings.ValidatesInput && body.UnreadLength > type.Limit)
        {
            throw ChannelException.CreateInvalid(
                new Violation(Array.Empty<uint>(), Requirement.Limit)
            );
        }
        body.Validates = settings.ValidatesInput;
        Message message;
        try
        {
            message = codec.DecodeMessage(type, body);
        }
        catch (ValidationException error)
        {
            throw ChannelException.ConvertError(error);
        }
        body.VerifyEnd();
        return message;
    }
}
