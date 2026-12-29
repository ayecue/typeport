#nullable enable
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Diagnostics.Events;

/// <summary>Counts the sessions of one channel, even while the log excludes their events.</summary>
internal sealed class EventRoute : IRouteEventSink
{
    private readonly EventLog log;
    private readonly uint channel;
    private readonly Role role;
    private long session;

    public EventRoute(EventLog log, uint channel, Role role)
    {
        this.log = log;
        this.channel = channel;
        this.role = role;
    }

    public void RecordActivation(VersionNumber core, VersionNumber protocol)
    {
        session++;
        log.Append(
            new LogEvent(
                LogEventKind.SessionActivation,
                LogSeverity.Information,
                channel,
                role,
                session,
                core: core,
                protocol: protocol
            )
        );
    }

    public void RecordSessionEnd(ErrorCode reason) =>
        Append(LogEventKind.SessionEnd, LogSeverity.Information, session, reason);

    public void RecordDegradation() =>
        Append(LogEventKind.HealthDegradation, LogSeverity.Warning, session);

    public void RecordRecovery() =>
        Append(LogEventKind.HealthRecovery, LogSeverity.Information, session);

    public void RecordClose(ErrorCode reason, HandshakeState state, bool isLocal) =>
        Append(
            LogEventKind.ChannelClosure,
            isLocal && reason == ErrorCode.Overload ? LogSeverity.Warning : LogSeverity.Information,
            state == HandshakeState.Success ? session : null,
            reason,
            state
        );

    // Both omit the session, because a previous one is unrelated to the client that tried to open.
    public void RecordHandshakeFailure(HandshakeState state, ErrorCode? reason) =>
        Append(LogEventKind.HandshakeFailure, LogSeverity.Warning, null, reason, state);

    public void RecordRefusal(HandshakeState state, ErrorCode reason) =>
        Append(LogEventKind.HandshakeRefusal, LogSeverity.Warning, null, reason, state);

    private void Append(
        LogEventKind kind,
        LogSeverity severity,
        long? session,
        ErrorCode? reason = null,
        HandshakeState? state = null
    ) =>
        log.Append(
            new LogEvent(kind, severity, channel, role, session, reason: reason, state: state)
        );
}
