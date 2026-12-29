#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class FrameLimits
{
    private readonly long maxMessage;
    private readonly NotificationSender sender;
    private readonly EndpointDispatch dispatch;

    public FrameLimits(long maxMessage, NotificationSender sender, EndpointDispatch dispatch)
    {
        this.maxMessage = maxMessage;
        this.sender = sender;
        this.dispatch = dispatch;
    }

    public bool Allows(FrameKind kind, long length) =>
        length <= maxMessage || FrameLayout.IsControl(kind);

    public void Refuse(ChannelLifecycle sessions, uint connection, FrameKind kind, uint? id)
    {
        var current = sessions.GetSession();
        if (
            current == null
            || connection != current.Connection
            || id == null
            || !current.Exchanges.IsWritable
        )
            return;
        var store = current.Exchanges;
        switch (kind)
        {
            case FrameKind.Message:
                if (store.FindRequest(id.Value) == null)
                    sender.Reject(sessions, current, id.Value, ErrorCode.Overload);
                break;
            case FrameKind.MessageItem:
            case FrameKind.MessageItems:
            case FrameKind.MessageEnd:
                store.FindRequest(id.Value)?.Reject(ErrorCode.Overload);
                break;
            case FrameKind.ResponseStart:
            case FrameKind.ResponseItem:
            case FrameKind.ResponseItems:
                store.FindCall(id.Value)?.CancelOversizedResponse();
                break;
            case FrameKind.ResponseEnd:
            case FrameKind.Failure:
                store
                    .FindCall(id.Value)
                    ?.Receive(dispatch, new Frame(kind) { Id = id, Code = ErrorCode.Overload });
                break;
        }
    }
}
