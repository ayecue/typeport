#nullable enable
using System;
using Typeport.Duplex.Internal.Diagnostics.Events;

namespace Typeport.Duplex.Diagnostics.Events;

/// <summary>
/// The only reader of a transport's log, which it does not make the transport outlive. Requires the hub's owner until
/// the transport has ended, then one thread at a time.
/// </summary>
public sealed class LogReader
{
    private readonly EventLog log;

    internal LogReader(EventLog log) => this.log = log;

    public int UnreadCount => log.UnreadCount;

    /// <summary>Events that newer ones replaced before they were read.</summary>
    public long LostEvents => log.LostEvents;

    /// <summary>Set even if the log excludes <see cref="LogEventKind.TransportEnded"/>.</summary>
    public ErrorCode? EndReason => log.EndReason;

    /// <summary>Null before the end and for an unknown cause.</summary>
    public FailureCategory? Failure => log.Failure;

    /// <summary>Moves the oldest events to <paramref name="target"/> and returns their number.</summary>
    public int Read(Span<LogEvent> target) => log.Read(target);
}
