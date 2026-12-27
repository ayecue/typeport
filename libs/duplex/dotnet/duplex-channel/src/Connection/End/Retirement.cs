#nullable enable

using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class SessionRetirement
{
    private readonly ChannelLifecycle lifecycle;
    private readonly FrameOutput output;
    private readonly ControlWriter controls;
    private readonly FinalClose finalClose;
    private readonly ChannelEventSource events;

    public SessionRetirement(
        ChannelLifecycle lifecycle,
        FrameOutput output,
        ControlWriter controls,
        FinalClose finalClose,
        ChannelEventSource events
    )
    {
        this.lifecycle = lifecycle;
        this.output = output;
        this.controls = controls;
        this.finalClose = finalClose;
        this.events = events;
    }

    public bool IsReleasing { get; private set; }

    /// <summary>The connection that timed out, until its <c>Close</c> is written.</summary>
    public uint? UnsentConnection { get; private set; }

    public void Reset() => UnsentConnection = null;

    public void Retire(ActiveSession session, ErrorCode reason, bool notifyRemote)
    {
        var terminal = lifecycle.CloseReason != null;
        UnsentConnection = notifyRemote ? session.Connection : null;
        // Release and the timeout write call arbitrary strategy and driver code. Neither
        // a new Open nor a nested terminal Close may publish before this session's End.
        IsReleasing = true;
        var failure = new CallbackFailure();
        failure.Invoke(() => session.End(reason));
        failure.Invoke(() => output.Release(session.Connection));
        failure.Invoke(() =>
        {
            if (
                notifyRemote
                && lifecycle.GetEndReason() == null
                && controls.TryWrite(
                    lifecycle,
                    new Control(FrameKind.Close) { Reason = reason },
                    session.Connection
                )
            )
                UnsentConnection = null;
        });
        IsReleasing = false;
        PublishEnd(reason, terminal, ref failure);
        failure.ThrowOnFailure();
    }

    private void PublishEnd(ErrorCode reason, bool terminal, ref CallbackFailure failure)
    {
        var generation = lifecycle.Generation;
        failure.Invoke(() => events.RaiseEnd(reason));
        var connection = UnsentConnection;
        UnsentConnection = null;
        if (lifecycle.Generation == generation)
        {
            // A terminal Close during timeout cleanup supersedes an unsent timeout.
            if (!terminal && lifecycle.CloseReason != null)
                failure.Invoke(() => finalClose.Send(connection));
            else if (!terminal)
                failure.Invoke(lifecycle.HandleSessionEnd);
        }
    }
}
