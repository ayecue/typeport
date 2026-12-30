#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ChannelEndpoint : IEndpoint
{
    private readonly EndpointRoute route;
    private readonly ProtocolDefinition protocol;
    private readonly ChannelLifecycle lifecycle;
    private readonly SliceReceiver receiver;

    public ChannelEndpoint(
        EndpointRoute route,
        ProtocolDefinition protocol,
        ChannelLifecycle lifecycle,
        SliceReceiver receiver
    )
    {
        this.route = route;
        this.protocol = protocol;
        this.lifecycle = lifecycle;
        this.receiver = receiver;
    }

    public void Attach(EndpointPolicy policy)
    {
        lifecycle.Attach(policy);
        route.Attach(this, protocol.Security, protocol.RequiresSignedBatches);
        lifecycle.AttachRelease(route.Detach);
    }

    public bool IsClosed => lifecycle.CloseReason != null;

    public void Start(ErrorCode? failure)
    {
        if (IsClosed)
            lifecycle.FinishClose();
        else if (failure != null)
        {
            ReportCoreMismatch(failure.Value);
            lifecycle.Close(failure.Value, false);
        }
        else
            lifecycle.Start();
    }

    public void Receive(InboundSlice slice) =>
        receiver.ReadFrames(slice.CreateReader(), slice.Connection, slice.Core);

    public bool HasPendingPeerClose => lifecycle.GetSession()?.PeerClose != null;

    public void HandleDisconnect() => lifecycle.Close(ErrorCode.ConnectionLoss, false);

    public void Close(ErrorCode reason)
    {
        ReportCoreMismatch(reason);
        lifecycle.Close(reason, true);
    }

    private void ReportCoreMismatch(ErrorCode reason)
    {
        if (reason == ErrorCode.VersionMismatch && !IsClosed && route.PeerCore is { } peerCore)
            lifecycle.ReportCoreMismatch(peerCore);
    }
}
