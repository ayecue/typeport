#nullable enable
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Diagnostics.Events;

/// <summary>Counts the sessions of one channel, even while the log excludes their events.</summary>
internal sealed class EventRoute : IRouteEvents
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
                LogEventKind.SessionActivated,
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
        Append(LogEventKind.SessionEnded, LogSeverity.Information, session, reason);

    public void RecordDegradation() =>
        Append(LogEventKind.HealthDegraded, LogSeverity.Warning, session);

    public void RecordRecovery() =>
        Append(LogEventKind.HealthRecovered, LogSeverity.Information, session);

    public void RecordClose(ErrorCode reason, OpeningState state, bool isLocal) =>
        Append(
            LogEventKind.ChannelClosed,
            isLocal && reason == ErrorCode.Overload ? LogSeverity.Warning : LogSeverity.Information,
            state == OpeningState.Active ? session : null,
            reason,
            state
        );

    // Both omit the session, because a previous one is unrelated to the client that tried to open.
    public void RecordOpeningFailure(OpeningState state, ErrorCode? reason) =>
        Append(LogEventKind.OpeningFailed, LogSeverity.Warning, null, reason, state);

    public void RecordRefusal(OpeningState state, ErrorCode reason) =>
        Append(LogEventKind.HandshakeRefused, LogSeverity.Warning, null, reason, state);

    private void Append(
        LogEventKind kind,
        LogSeverity severity,
        long? session,
        ErrorCode? reason = null,
        OpeningState? state = null
    ) =>
        log.Append(
            new LogEvent(kind, severity, channel, role, session, reason: reason, state: state)
        );
}
