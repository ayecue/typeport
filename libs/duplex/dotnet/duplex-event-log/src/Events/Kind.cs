#nullable enable
namespace Typeport.Duplex.Diagnostics.Events;

public enum LogEventKind
{
    SessionActivated,

    /// <summary>The channel may listen for another session.</summary>
    SessionEnded,

    ChannelClosed,

    /// <summary>
    /// The client ended without a session, or the provider could not prepare its response. For the client it replaces
    /// <see cref="ChannelClosed"/>, unless its application closed the channel.
    /// </summary>
    OpeningFailed,

    /// <summary>The provider's application refused a client or failed to decide.</summary>
    HandshakeRefused,

    HealthDegraded,

    HealthRecovered,

    TransportEnded,
}
