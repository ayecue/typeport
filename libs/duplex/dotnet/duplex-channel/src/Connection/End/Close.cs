#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

/// <summary>Retains the last connection until its <c>Close</c> commits or the transport ends.</summary>
internal sealed class FinalClose
{
    private readonly ChannelLifecycle lifecycle;
    private readonly Transport transport;
    private readonly FrameOutput output;
    private readonly ControlWriter controls;
    private readonly CapacityRetry retry;
    private readonly ChannelEventSource events;
    private Action? detach;
    private uint? connection;

    public FinalClose(
        ChannelLifecycle lifecycle,
        Transport transport,
        FrameOutput output,
        ControlWriter controls,
        CapacityRetry retry,
        ChannelEventSource events
    )
    {
        this.lifecycle = lifecycle;
        this.transport = transport;
        this.output = output;
        this.controls = controls;
        this.retry = retry;
        this.events = events;
    }

    public void Attach(Action detach) => this.detach = detach;

    public void Send(uint? connection)
    {
        this.connection = connection;
        TrySend();
    }

    private void TrySend()
    {
        if (connection is uint current && transport.EndReason == null)
        {
            var close = new Control(FrameKind.Close) { Reason = lifecycle.CloseReason!.Value };
            if (controls.TryWrite(lifecycle, close, current))
                // Another channel's batch can precede a delayed Close, whose alias would outlive an earlier release.
                output.Release(current);
            else if (transport.EndReason == null)
            {
                retry.Schedule(TrySend);
                return;
            }
        }
        Finish();
    }

    public void HandleTransportEnd()
    {
        if (connection != null && transport.EndReason != null)
            Finish();
    }

    private void Finish()
    {
        if (detach == null)
            return;
        retry.Cancel();
        connection = null;
        var release = detach;
        detach = null;
        // A failed flush disconnects the transport, which can surface the callback errors of other channels.
        var failure = new CallbackFailure();
        failure.Invoke(output.Route.FlushAll);
        lifecycle.Monitor?.FinishClose();
        failure.Invoke(lifecycle.Detach);
        failure.Invoke(release);
        failure.Invoke(() => events.RaiseClose(lifecycle.CloseReason!.Value));
        // During hub shutdown this check can run inline.
        failure.Invoke(output.Route.CheckShutdown);
        failure.ThrowOnFailure();
    }
}
