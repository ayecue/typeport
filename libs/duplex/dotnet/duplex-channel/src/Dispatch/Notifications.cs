#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class NotificationDispatch
{
    private readonly ISessionView sessions;
    private readonly BodyReader reader;
    private readonly Router router;
    private readonly ChannelMonitor? monitor;

    public NotificationDispatch(
        ISessionView sessions,
        BodyReader reader,
        Router router,
        ChannelMonitor? monitor
    )
    {
        this.sessions = sessions;
        this.reader = reader;
        this.router = router;
        this.monitor = monitor;
    }

    public void Enqueue(
        EndpointDispatch dispatch,
        ActiveSession session,
        MessageType type,
        Frame frame,
        FragmentMark? mark,
        PooledBuffer? lease = null,
        MessageType? remoteType = null
    )
    {
        session.PendingDeliveries++;
        dispatch.Enqueue(
            new QueuedNotification(this, session, type, remoteType ?? type, frame),
            frame,
            mark,
            lease
        );
    }

    private sealed class QueuedNotification : IDispatchWork
    {
        private readonly NotificationDispatch notifications;
        private readonly ActiveSession session;
        private readonly MessageType type;
        private readonly MessageType remoteType;
        private readonly Frame frame;

        public QueuedNotification(
            NotificationDispatch notifications,
            ActiveSession session,
            MessageType type,
            MessageType remoteType,
            Frame frame
        )
        {
            this.notifications = notifications;
            this.session = session;
            this.type = type;
            this.remoteType = remoteType;
            this.frame = frame;
        }

        public void Dispatch() => notifications.Dispatch(session, type, remoteType, frame);
    }

    private void Dispatch(
        ActiveSession session,
        MessageType type,
        MessageType remoteType,
        Frame frame
    )
    {
        session.Exchanges.ReleaseInput();
        session.PendingDeliveries--;
        if (sessions.GetSession() != session || remoteType.Since > session.Protocol.Minor)
        {
            return;
        }
        Message message;
        var depth = CallbackScope.Depth;
        try
        {
            if (session.Migration is { } migration)
            {
                var raw = reader.Read(session.OlderCodec!, remoteType, frame.Body!);
                var intercepted = migration.InterceptInbound(remoteType, raw);
                if (intercepted.Kind != InterceptOutcomeKind.Pass)
                    return;
                message = migration.ConvertInboundMessage(remoteType, raw);
            }
            else
            {
                message = reader.Read(type, frame.Body!);
            }
        }
        catch (Exception error) when (CallbackScope.Depth == depth)
        {
            if (sessions.GetSession() == session)
                monitor?.CountInvalidNotification(error);
            return;
        }
        try
        {
            if (sessions.GetSession() == session)
                router.Notify(message);
        }
        catch (ChannelException)
        {
            // A send from a handler can exceed the peer's queue limit, which must not terminate the hub.
        }
    }
}
