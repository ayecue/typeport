#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class NotificationQueue
{
    private readonly LinkedList<QueuedMessage> queue = new();
    private readonly ChannelSettings settings;
    private readonly NotificationPreparation preparation;
    private readonly ushort localMinor;

    public NotificationQueue(
        ChannelSettings settings,
        NotificationPreparation preparation,
        ushort localMinor
    )
    {
        this.settings = settings;
        this.preparation = preparation;
        this.localMinor = localMinor;
    }

    public int Count => queue.Count;

    public bool HasPending() => queue.Count != 0;

    public void CheckLimit()
    {
        if (queue.Count >= settings.MaxQueue)
            throw ChannelException.CreateRejection(ErrorCode.Overload);
    }

    public void Enqueue(
        ISessionView sessions,
        MessageType type,
        SendDescription description,
        Message message,
        Outbound? call
    )
    {
        CheckLimit();
        var generation = sessions.Generation;
        var body = preparation.Encode(type, description, message, localMinor);
        if (generation != sessions.Generation || sessions.GetEndReason() != null)
            throw ChannelException.CreateChannelEnd(
                sessions.GetEndReason() ?? ErrorCode.ClosedChannel
            );
        if (call?.IsEnded == true)
            return;
        CheckLimit();
        var node = queue.AddLast(new QueuedMessage(type, description, body, call, true));
        if (call != null)
            call.Queued = node;
    }

    public void Append(MessageType type, SendDescription description, byte[] body)
    {
        CheckLimit();
        if (
            FrameLayout.GetNotificationLength(description.MessageId, body.Length)
            > settings.MaxMessage
        )
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        queue.AddLast(new QueuedMessage(type, description, body, null, false));
    }

    public QueuedMessage Peek() => queue.First!.Value;

    public bool IsHead(QueuedMessage message) => queue.First?.Value == message;

    public bool TryDequeue(QueuedMessage message)
    {
        if (!IsHead(message))
            return false;
        queue.RemoveFirst();
        if (message.Call != null)
            message.Call.Queued = null;
        return true;
    }

    public void Clear() => queue.Clear();
}
