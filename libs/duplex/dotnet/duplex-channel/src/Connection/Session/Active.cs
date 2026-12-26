#nullable enable
using Typeport.Duplex.Integration;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Channel;

// Callbacks capture this reference because a connection number can repeat.
internal sealed class ActiveSession
{
    public ExchangeStore Exchanges { get; private set; } = null!;

    public ActiveSession(HandshakeMessage ack, VersionNumber peerVersion)
    {
        Identity = ack.Identity;
        Core = ack.Core;
        var note = ack.Control.Deprecation;
        Metadata = new ActiveConnection(
            ack.Connection,
            ack.Protocol,
            note == null ? null : peerVersion,
            note
        );
    }

    public object Identity { get; }
    public ActiveConnection Metadata { get; }
    public VersionNumber Core { get; }
    public uint Connection => Metadata.Connection;
    public VersionNumber Protocol => Metadata.Version;

    public ErrorCode? EndReason { get; private set; }

    public int PendingDeliveries { get; set; }

    public ErrorCode? PeerClose { get; set; }

    public bool IsPreparingNotification { get; set; }

    public bool IsCheckingRejectionCapacity { get; set; }

    public SendSession CreateSendSession() => new SendSession(Protocol.Major, Protocol.Minor);

    public void Install(ExchangeStore exchanges)
    {
        Exchanges = exchanges;
        exchanges.Install(this);
    }

    public void End(ErrorCode reason)
    {
        EndReason = reason;
        Exchanges.Close(reason);
    }
}
