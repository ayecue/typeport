#nullable enable
namespace Typeport.Duplex.Integration;

public readonly struct ChannelOccupancy
{
    public ChannelOccupancy(
        HandshakeState state,
        int preconnectionMessages,
        int outboundRequests,
        int inboundRequests,
        int? awaitingCredit
    )
    {
        HandshakeState = state;
        PreconnectionMessages = preconnectionMessages;
        OutboundRequests = outboundRequests;
        InboundRequests = inboundRequests;
        AwaitingCredit = awaitingCredit;
    }

    public HandshakeState HandshakeState { get; }

    /// <summary>Notifications and requests sent before the session became active and not written yet.</summary>
    public int PreconnectionMessages { get; }

    /// <summary>Includes requests that are not written yet, and canceled ones until the peer has ended them.</summary>
    public int OutboundRequests { get; }

    public int InboundRequests { get; }

    /// <summary>
    /// Streams of both directions with an item that the peer has not granted credit for. Null without a detailed read.
    /// </summary>
    public int? AwaitingCredit { get; }
}
