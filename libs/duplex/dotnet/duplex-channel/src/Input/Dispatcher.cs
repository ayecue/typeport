#nullable enable
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Protocol;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class FrameDispatcher
{
    private readonly ChannelLifecycle lifecycle;
    private readonly MessageCatalog catalog;
    private readonly EndpointDispatch dispatch;
    private readonly NotificationDispatch notifications;
    private readonly RequestDispatch requests;
    private readonly NotificationSender sender;

    public FrameDispatcher(
        ChannelLifecycle lifecycle,
        MessageCatalog catalog,
        EndpointDispatch dispatch,
        NotificationDispatch notifications,
        RequestDispatch requests,
        NotificationSender sender
    )
    {
        this.lifecycle = lifecycle;
        this.catalog = catalog;
        this.dispatch = dispatch;
        this.notifications = notifications;
        this.requests = requests;
        this.sender = sender;
    }

    public void Dispatch(
        uint connection,
        Frame frame,
        FragmentMark? mark,
        PooledBuffer? lease = null
    )
    {
        if (frame.Control != null)
        {
            lifecycle.HandleControl(frame.Control, connection);
            return;
        }
        var current = lifecycle.GetSession();
        if (
            lifecycle.GetEndReason() != null
            || current == null
            || connection != current.Connection
            || current.Exchanges.IsClosed
        )
        {
            return;
        }
        lifecycle.RecordActivity();
        if (!lifecycle.IsCurrent(current) || current.Exchanges.IsClosed)
        {
            return;
        }
        var store = current.Exchanges;
        if (frame.Kind != FrameKind.Message)
        {
            DispatchExchange(store, frame, lease);
            return;
        }
        MessageType? type;
        MessageType? remoteType = null;
        if (current.Migration is { } migration)
        {
            var olderType = migration.FindOlderInbound(frame.TypeId);
            if (olderType == null)
            {
                if (frame.Id != null && store.FindRequest(frame.Id.Value) == null)
                    sender.Reject(lifecycle, current, frame.Id.Value, ErrorCode.UnhandledMessage);
                return;
            }
            remoteType = olderType;
            if (migration.IsIntercepted(olderType))
            {
                type = olderType;
            }
            else
            {
                type = migration.ResolveLocalType(olderType);
                if (type == null)
                {
                    if (frame.Id != null && store.FindRequest(frame.Id.Value) == null)
                        sender.Reject(
                            lifecycle,
                            current,
                            frame.Id.Value,
                            ErrorCode.UnsupportedVersion
                        );
                    return;
                }
            }
        }
        else
        {
            type = catalog.FindInbound(frame.TypeId);
        }
        if (frame.Id == null)
        {
            if (type != null && !type.HasResponse)
            {
                if (store.TryReserveInput())
                    notifications.Enqueue(dispatch, current, type, frame, mark, lease, remoteType);
                else
                    lifecycle.Close(ErrorCode.Overload, true);
            }
            return;
        }
        var exchangeId = frame.Id.Value;
        if (store.FindRequest(exchangeId) != null)
        {
            return;
        }
        if (type == null || !type.HasResponse)
        {
            sender.Reject(lifecycle, current, exchangeId, ErrorCode.UnhandledMessage);
            return;
        }
        if (!store.TryReserveInput())
        {
            sender.Reject(lifecycle, current, exchangeId, ErrorCode.Overload);
            return;
        }
        requests.Enqueue(dispatch, current, type, frame, lease, remoteType);
    }

    private void DispatchExchange(ExchangeStore store, Frame frame, PooledBuffer? lease)
    {
        var id = frame.Id!.Value;
        switch (frame.Kind)
        {
            case FrameKind.MessageCredit:
                store.FindCall(id)?.Grant(frame.Count);
                break;
            case FrameKind.ResponseCredit:
                store.FindRequest(id)?.Grant(frame.Count);
                break;
            case FrameKind.Cancel:
                store.FindRequest(id)?.Reject(ErrorCode.Cancellation);
                break;
            case FrameKind.MessageItem:
            case FrameKind.MessageItems:
            case FrameKind.MessageEnd:
                store.FindRequest(id)?.Receive(dispatch, frame, lease);
                break;
            default:
                store.FindCall(id)?.Receive(dispatch, frame, lease);
                break;
        }
    }
}
