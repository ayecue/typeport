#nullable enable
namespace Typeport.Duplex.Diagnostics.Events;

/// <summary>Contains no payloads, request IDs, connection numbers or text from the peer.</summary>
public readonly struct LogEvent
{
    internal LogEvent(
        LogEventKind kind,
        LogSeverity severity,
        uint? channel = null,
        Role? role = null,
        long? session = null,
        VersionNumber? core = null,
        VersionNumber? protocol = null,
        ErrorCode? reason = null,
        FailureCategory? failure = null,
        HandshakeState? state = null,
        long sequence = 0
    )
    {
        Kind = kind;
        Severity = severity;
        Channel = channel;
        Role = role;
        Session = session;
        Core = core;
        Protocol = protocol;
        Reason = reason;
        Failure = failure;
        HandshakeState = state;
        Sequence = sequence;
    }

    /// <summary>Starts at 1 in each transport. A gap marks lost events.</summary>
    public long Sequence { get; }

    public LogEventKind Kind { get; }

    public LogSeverity Severity { get; }

    /// <summary>The protocol's <see cref="ProtocolDefinition.ChannelId"/>.</summary>
    public uint? Channel { get; }

    public Role? Role { get; }

    /// <summary>The current session of the channel, or the one that the event ends. Counted from 1.</summary>
    public long? Session { get; }

    public VersionNumber? Core { get; }

    public VersionNumber? Protocol { get; }

    public ErrorCode? Reason { get; }

    public FailureCategory? Failure { get; }

    /// <summary>The channel's state before it closed, failed to open or refused a client.</summary>
    public HandshakeState? HandshakeState { get; }

    internal LogEvent AssignSequence(long sequence) =>
        new LogEvent(
            Kind,
            Severity,
            Channel,
            Role,
            Session,
            Core,
            Protocol,
            Reason,
            Failure,
            HandshakeState,
            sequence
        );
}
