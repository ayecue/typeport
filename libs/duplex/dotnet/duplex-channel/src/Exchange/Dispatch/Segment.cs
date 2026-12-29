#nullable enable
using System;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Channel;

internal readonly struct SegmentReader
{
    private readonly ChannelSettings settings;
    private readonly BinaryReader body;
    private readonly ActiveSession? session;
    private readonly MessageType localType;
    private readonly MessageType remoteType;

    public SegmentReader(ExchangeEntry entry, BinaryReader body, MessageType? remoteType = null)
    {
        settings = entry.Store.Settings;
        session = entry.Store.Session;
        localType = entry.Type;
        this.remoteType = remoteType ?? entry.Type;
        this.body = body;
        body.Validates = settings.ValidatesInput;
        if (settings.ValidatesInput && body.UnreadLength > this.remoteType.Limit)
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

    public T ReadMigratedItem<T>(FrameKind kind, StreamType stream, ulong count)
    {
        if (settings.ValidatesInput && stream.MaxItems is uint maximum && count > maximum)
            throw CreateInvalid(Requirement.MaxLength);
        return ReadMigrated<T>(kind, stream.Item);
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

    public T ReadMigrated<T>(FrameKind kind, PayloadType? localPayloadType)
    {
        var value = ReadMigratedObject(kind, localPayloadType);
        return value == null ? default! : (T)value;
    }

    public object? ReadMigratedObject(FrameKind kind, PayloadType? localPayloadType)
    {
        if (session?.Migration is not { } migration)
            return Read(localPayloadType);

        var isResponse =
            kind
            is FrameKind.ResponseStart
                or FrameKind.ResponseItem
                or FrameKind.ResponseEnd
                or FrameKind.Failure;
        var olderType = isResponse ? migration.ResolveOlderType(localType) : remoteType;
        var olderPayloadType = kind switch
        {
            FrameKind.MessageItem => olderType.Exchange?.RequestStream?.Item,
            FrameKind.MessageEnd => olderType.Exchange?.RequestStream?.End,
            FrameKind.ResponseStart => olderType.Exchange?.ResponseStream?.Start,
            FrameKind.ResponseItem => olderType.Exchange?.ResponseStream?.Item,
            FrameKind.ResponseEnd => olderType.Exchange?.ResponseEnd,
            FrameKind.Failure => olderType.Exchange?.Failure,
            _ => null,
        };
        var raw =
            olderPayloadType == null
                ? default(Unit)
                : session.OlderCodec!.DecodePayload(olderPayloadType, body);
        body.VerifyEnd();
        return migration.ConvertInboundSegment(kind, olderType, raw);
    }
}
