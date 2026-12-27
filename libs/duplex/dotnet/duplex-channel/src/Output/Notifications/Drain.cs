#nullable enable
using System;
using Typeport.Duplex.Strategy;
using Typeport.Typecast.Binary.Errors;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class NotificationDrain
{
    private readonly long maxMessage;
    private readonly ISendPolicy<MessageType> policy;
    private readonly ushort localMinor;
    private readonly FrameOutput output;
    private readonly CapacityRetry retry;
    private readonly RejectionWriter rejections;
    private readonly NotificationQueue notifications;
    private readonly NotificationPreparation preparation;

    public NotificationDrain(
        long maxMessage,
        ISendPolicy<MessageType> policy,
        ushort localMinor,
        FrameOutput output,
        CapacityRetry retry,
        RejectionWriter rejections,
        NotificationQueue notifications,
        NotificationPreparation preparation
    )
    {
        this.maxMessage = maxMessage;
        this.policy = policy;
        this.localMinor = localMinor;
        this.output = output;
        this.retry = retry;
        this.rejections = rejections;
        this.notifications = notifications;
        this.preparation = preparation;
    }

    public bool HasPending() => rejections.HasPending() || notifications.HasPending();

    public void UpdateRetry(ActiveSession session)
    {
        if (rejections.HasPending() || session.Exchanges.Writes.HasPending)
            retry.Schedule(session);
        else if (!notifications.HasPending() && retry.IsScheduled())
            retry.Cancel();
    }

    public bool DrainQueue(ChannelLifecycle lifecycle, ActiveSession session)
    {
        if (!lifecycle.IsCurrent(session) || session.IsPreparingNotification)
            return false;
        var writes = session.Exchanges.Writes;
        if (HasPending())
        {
            rejections.DrainQueue(lifecycle, session);
            while (
                lifecycle.IsCurrent(session)
                && !rejections.HasPending()
                && notifications.HasPending()
            )
            {
                if (!SendNext(lifecycle, session))
                    break;
            }
            if (!lifecycle.IsCurrent(session))
                return false;
        }
        else if (!writes.HasPending)
            return true;
        if (!HasPending())
            writes.Resume(output);
        if (!lifecycle.IsCurrent(session))
            return false;
        if (HasPending() || writes.HasPending)
        {
            retry.Schedule(session);
            return false;
        }
        retry.Cancel();
        return true;
    }

    private bool SendNext(ChannelLifecycle sessions, ActiveSession session)
    {
        var message = notifications.Peek();
        var encoding = message.NeedsNegotiation
            ? policy.SelectPending(message.Type, session.CreateSendSession())
            : PendingEncoding.Copy;
        if (encoding == PendingEncoding.Unavailable)
        {
            notifications.TryDequeue(message);
            message.Call?.FailBeforeCommit(ChannelException.CreateUnavailable());
            return true;
        }
        if (encoding == PendingEncoding.Encode)
        {
            if (!output.HasCapacity() || !sessions.IsCurrent(session))
                return false;
            // A capacity callback can drain the original head before we enter the codec.
            if (!notifications.IsHead(message))
                return true;
            session.IsPreparingNotification = true;
            byte[]? conversion;
            try
            {
                conversion = preparation.ConvertToMinor(sessions, session, message, localMinor);
            }
            catch (Exception error)
            {
                // A failed codec, even a nested Overload, produced no usable frame.
                // Only driver pressure outside the codec can defer this head.
                if (
                    sessions.IsCurrent(session)
                    && notifications.TryDequeue(message)
                    && message.Call != null
                )
                {
                    message.Call.FailBeforeCommit(error);
                    return true;
                }
                if (error is ChannelException || error is DecodeException)
                    return true;
                if (sessions.IsCurrent(session) && notifications.HasPending())
                    retry.Schedule(session);
                throw;
            }
            finally
            {
                session.IsPreparingNotification = false;
            }
            if (conversion == null || !sessions.IsCurrent(session))
                return false;
            if (!notifications.IsHead(message))
                return true;
            message.ReplaceBody(conversion);
        }
        return TrySendHead(sessions, session, message);
    }

    private bool TrySendHead(
        ChannelLifecycle sessions,
        ActiveSession session,
        QueuedMessage message
    )
    {
        if (!output.TryBegin(session.Connection, session.Protocol.Minor, maxMessage, out var frame))
            return false;
        using (frame)
        {
            if (!sessions.IsCurrent(session) || rejections.HasPending())
                return false;
            // A driver callback may already have drained this prefix.
            if (!notifications.TryDequeue(message))
                return true;
            frame.Encoder.WriteEncodedMessage(
                message.Description.MessageId,
                message.Call?.Id,
                message.Body
            );
            try
            {
                if (message.Call == null)
                    frame.Commit();
                else
                    message.Call.Commit(frame);
            }
            catch (ChannelException error)
                when (error.Code == ErrorCode.Overload && message.Call?.IsCommitted != true)
            {
                message.Call?.FailBeforeCommit(error);
            }
        }
        return true;
    }
}
