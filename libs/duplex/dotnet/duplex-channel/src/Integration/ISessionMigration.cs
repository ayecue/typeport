#nullable enable

namespace Typeport.Duplex.Integration;

public interface ISessionMigration
{
    ProtocolBinding OlderBinding { get; }
    MessageType? FindOlderInbound(uint typeId);
    MessageType? ResolveLocalType(MessageType olderType);
    MessageType ResolveOlderType(MessageType localType);
    bool IsIntercepted(MessageType olderType);
    InterceptResult InterceptInbound(MessageType olderType, Message message);
    Message ConvertInboundMessage(MessageType olderType, Message message);
    Message ConvertOutboundMessage(MessageType localType, Message message);
    object? ConvertInboundSegment(FrameKind segment, MessageType olderType, object? value);
    object? ConvertOutboundSegment(FrameKind segment, MessageType localType, object? value);
    object? MigrateOpen(object? value);
    object? MigrateAck(object? value);
    object? MigrateRefusal(object? value);
}
