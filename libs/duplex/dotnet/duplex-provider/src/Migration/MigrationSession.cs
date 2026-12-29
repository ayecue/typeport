#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Provider;

internal sealed class MigrationSession : ISessionMigration
{
    private readonly IReadOnlyList<Migration> steps;
    private readonly Dictionary<uint, MessageType> olderInbound = new();

    public MigrationSession(ProtocolBinding olderBinding, IReadOnlyList<Migration> steps)
    {
        OlderBinding = olderBinding;
        this.steps = steps;
        foreach (var message in olderBinding.Definition.Messages[(int)Role.Provider])
            olderInbound[message.Id] = message;
    }

    public ProtocolBinding OlderBinding { get; }

    public MessageType? FindOlderInbound(uint typeId) =>
        olderInbound.TryGetValue(typeId, out var type) ? type : null;

    public MessageType? ResolveLocalType(MessageType olderType)
    {
        var current = olderType;
        for (var i = 0; i < steps.Count; i++)
        {
            var next = steps[i].GetNewerType(current);
            if (next == null)
                return null;
            current = next;
        }
        return current;
    }

    public MessageType ResolveOlderType(MessageType localType)
    {
        var current = localType;
        for (var i = steps.Count - 1; i >= 0; i--)
        {
            current = steps[i].GetOlderType(current) ?? throw ChannelException.CreateUnavailable();
        }
        return current;
    }

    public bool IsIntercepted(MessageType olderType) => steps[0].IsIntercepted(olderType);

    public InterceptResult InterceptInbound(MessageType olderType, Message message) =>
        steps[0].Intercept(olderType, message);

    public Message ConvertInboundMessage(MessageType olderType, Message message) =>
        (Message)MigrateUp(FrameKind.Message, olderType, message)!;

    public Message ConvertOutboundMessage(MessageType localType, Message message) =>
        (Message)MigrateDown(FrameKind.Message, localType, message)!;

    public object? ConvertInboundSegment(FrameKind segment, MessageType olderType, object? value) =>
        MigrateUp(segment, olderType, value);

    public object? ConvertOutboundSegment(
        FrameKind segment,
        MessageType localType,
        object? value
    ) => MigrateDown(segment, localType, value);

    public object? MigrateOpen(object? value)
    {
        var current = value;
        for (var i = 0; i < steps.Count; i++)
            current = steps[i].MigrateOpen(current);
        return current;
    }

    public object? MigrateAck(object? value)
    {
        var current = value;
        for (var i = steps.Count - 1; i >= 0; i--)
            current = steps[i].MigrateAck(current);
        return current;
    }

    public object? MigrateRefusal(object? value)
    {
        var current = value;
        for (var i = steps.Count - 1; i >= 0; i--)
            current = steps[i].MigrateRefusal(current);
        return current;
    }

    private object? MigrateUp(FrameKind segment, MessageType type, object? value)
    {
        var currentType = type;
        var currentValue = value;
        for (var i = 0; i < steps.Count; i++)
        {
            currentValue = steps[i].Rewrite(segment, currentType, currentValue);
            currentType =
                steps[i].GetNewerType(currentType) ?? throw ChannelException.CreateUnavailable();
        }
        return currentValue;
    }

    private object? MigrateDown(FrameKind segment, MessageType type, object? value)
    {
        var currentType = type;
        var currentValue = value;
        for (var i = steps.Count - 1; i >= 0; i--)
        {
            currentValue = steps[i].Rewrite(segment, currentType, currentValue);
            currentType =
                steps[i].GetOlderType(currentType) ?? throw ChannelException.CreateUnavailable();
        }
        return currentValue;
    }
}
