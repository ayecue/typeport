#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Diagnostics.Channel;

public readonly struct ChannelGauges
{
    internal ChannelGauges(in ChannelOccupancy occupancy, Health health)
    {
        HandshakeState = occupancy.HandshakeState;
        Health = health;
        PreconnectionMessages = occupancy.PreconnectionMessages;
        OutboundRequests = occupancy.OutboundRequests;
        InboundRequests = occupancy.InboundRequests;
        AwaitingCredit = occupancy.AwaitingCredit;
    }

    public HandshakeState HandshakeState { get; }

    /// <summary>The last health published for the current session.</summary>
    public Health Health { get; }

    /// <summary>Notifications and requests sent before the session became active and not written yet.</summary>
    public int PreconnectionMessages { get; }

    /// <summary>Includes requests that are not written yet, and canceled ones until the peer has ended them.</summary>
    public int OutboundRequests { get; }

    public int InboundRequests { get; }

    /// <summary>
    /// Streams of both directions with an item that the peer has not granted credit for. Null unless the sample is
    /// detailed or from the start of the cleanup.
    /// </summary>
    public int? AwaitingCredit { get; }
}
