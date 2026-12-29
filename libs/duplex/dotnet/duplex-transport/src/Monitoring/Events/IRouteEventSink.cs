#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>The events of one channel, under the rules of <see cref="IEventSink"/>.</summary>
public interface IRouteEventSink
{
    /// <summary>Starts a session. Connection numbers can repeat, so a sink counts sessions itself.</summary>
    void RecordActivation(VersionNumber core, VersionNumber protocol);

    void RecordSessionEnd(ErrorCode reason);

    void RecordDegradation();

    void RecordRecovery();

    /// <param name="state">
    /// The state before the close. <see cref="HandshakeState.Success"/> relates it to the session that it ended.
    /// </param>
    /// <param name="isLocal">False if the peer closed the channel.</param>
    void RecordClose(ErrorCode reason, HandshakeState state, bool isLocal);

    /// <summary>
    /// The client ended without a session, or the provider could not prepare its response. For the client it replaces
    /// <see cref="RecordClose"/>, unless its application closed the channel.
    /// </summary>
    void RecordHandshakeFailure(HandshakeState state, ErrorCode? reason);

    /// <summary>The provider's application refused a client or failed to decide.</summary>
    void RecordRefusal(HandshakeState state, ErrorCode reason);
}
