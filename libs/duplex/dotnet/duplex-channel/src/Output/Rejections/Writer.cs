#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class RejectionWriter
{
    private readonly RejectionQueue queue = new();
    private readonly LinkedList<Obligation> credits = new();
    private readonly LinkedList<Obligation> cancellations = new();
    private readonly FrameOutput output;
    private readonly long maxMessage;

    public RejectionWriter(FrameOutput output, long maxMessage)
    {
        this.output = output;
        this.maxMessage = maxMessage;
    }

    public void Clear()
    {
        queue.Clear();
        credits.Clear();
        cancellations.Clear();
    }

    public bool HasPending() =>
        queue.HasPending() || credits.Count != 0 || cancellations.Count != 0;

    public void Defer(LinkedListNode<Obligation> node, bool cancel) =>
        (cancel ? cancellations : credits).AddLast(node);

    public void Reject(ChannelLifecycle lifecycle, ActiveSession session, Rejection rejection)
    {
        // QueuedBytes may deliver another request synchronously.
        if (!queue.TryAdd(rejection))
            lifecycle.Close(ErrorCode.Overload, true);
        else if (!session.IsCheckingRejectionCapacity)
            DrainQueue(lifecycle, session);
    }

    public void DrainQueue(ChannelLifecycle lifecycle, ActiveSession session)
    {
        var depth = CallbackScope.Depth;
        try
        {
            while (lifecycle.IsCurrent(session) && HasPending())
            {
                if (!TryBegin(session, out var frame))
                {
                    if (lifecycle.IsCurrent(session) && !queue.CanDefer())
                        lifecycle.Close(ErrorCode.Overload, true);
                    return;
                }
                using (frame)
                {
                    if (!lifecycle.IsCurrent(session) || !HasPending())
                        return;
                    var obligation = credits.First ?? cancellations.First;
                    if (obligation != null)
                        obligation.Value.Encode(frame.Encoder);
                    else
                    {
                        var item = queue.Dequeue();
                        frame.Encoder.WriteRejection(item.ExchangeId, item.Code, item.Violation);
                    }
                    frame.Commit();
                }
            }
        }
        catch (ChannelException) when (CallbackScope.Depth == depth)
        {
            if (lifecycle.IsCurrent(session))
                lifecycle.Close(ErrorCode.Overload, true);
        }
    }

    private bool TryBegin(ActiveSession session, out FrameTransaction frame)
    {
        var previous = session.IsCheckingRejectionCapacity;
        session.IsCheckingRejectionCapacity = true;
        try
        {
            return output.TryBegin(
                session.Connection,
                session.Protocol.Minor,
                maxMessage,
                out frame
            );
        }
        finally
        {
            session.IsCheckingRejectionCapacity = previous;
        }
    }
}
