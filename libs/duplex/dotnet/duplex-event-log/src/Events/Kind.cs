#nullable enable
namespace Typeport.Duplex.Diagnostics.Events;

public enum LogEventKind
{
    SessionActivation,

    /// <summary>The channel may listen for another session.</summary>
    SessionEnd,

    ChannelClosure,

    /// <summary>
    /// The client ended without a session, or the provider could not prepare its response. For the client it replaces
    /// <see cref="ChannelClosure"/>, unless its application closed the channel.
    /// </summary>
    HandshakeFailure,

    /// <summary>The provider's application refused a client or failed to decide.</summary>
    HandshakeRefusal,

    HealthDegradation,

    HealthRecovery,

    TransportEnd,
}
