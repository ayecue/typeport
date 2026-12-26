#nullable enable
using System;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Channel;

internal readonly struct SegmentReader
{
    private readonly ChannelSettings settings;
    private readonly BinaryReader body;

    public SegmentReader(ExchangeEntry entry, BinaryReader body)
    {
        settings = entry.Store.Settings;
        this.body = body;
        body.Validates = settings.ValidatesInput;
        if (settings.ValidatesInput && body.UnreadLength > entry.Type.Limit)
            throw CreateInvalid(Requirement.Limit);
    }

    private static ChannelException CreateInvalid(Requirement requirement) =>
        ChannelException.CreateInvalid(new Violation(Array.Empty<uint>(), requirement));

    public T ReadItem<T>(StreamType stream, ulong count)
    {
        if (settings.ValidatesInput && stream.MaxItems is uint maximum && count > maximum)
            throw CreateInvalid(Requirement.MaxLength);
        return Read<T>(stream.Item);
    }

    public void ValidateEnd(StreamType? stream, ulong count)
    {
        if (settings.ValidatesInput && stream != null && count < stream.MinItems)
            throw CreateInvalid(Requirement.MinLength);
    }

    public T Read<T>(PayloadType? type)
    {
        var result = type == null ? default! : settings.Codec.DecodePayload<T>(type, body);
        body.VerifyEnd();
        return result;
    }

    public object? Read(PayloadType? type)
    {
        var result = type == null ? default(Unit) : settings.Codec.DecodePayload(type, body);
        body.VerifyEnd();
        return result;
    }
}
