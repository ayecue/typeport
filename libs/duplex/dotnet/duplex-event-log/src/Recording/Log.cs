#nullable enable
using System;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Diagnostics.Events;

/// <summary>A ring of the latest unread events. Appending never calls out, allocates or fails.</summary>
internal sealed class EventLog : IEventSink
{
    private readonly OwnerAccess access;
    private readonly LogSeverity minimum;
    private readonly LogEvent[] slots;
    private int first;
    private int count;
    private long sequence;
    private long lostEvents;
    private ErrorCode? endReason;
    private FailureCategory? failure;
    private bool hasEnded;
    private bool isReaderTaken;

    public EventLog(OwnerAccess access, LogOptions options)
    {
        this.access = access;
        minimum = options.Minimum;
        slots = new LogEvent[options.Capacity];
    }

    public int UnreadCount
    {
        get
        {
            access.Verify();
            return count;
        }
    }

    public long LostEvents
    {
        get
        {
            access.Verify();
            return lostEvents;
        }
    }

    public ErrorCode? EndReason
    {
        get
        {
            access.Verify();
            return endReason;
        }
    }

    public FailureCategory? Failure
    {
        get
        {
            access.Verify();
            return failure;
        }
    }

    public LogReader? TakeReader()
    {
        access.Verify();
        if (isReaderTaken)
            return null;
        isReaderTaken = true;
        return new LogReader(this);
    }

    public void Append(in LogEvent entry)
    {
        if (entry.Severity < minimum || hasEnded)
            return;
        if (count == slots.Length)
        {
            first = (first + 1) % slots.Length;
            count--;
            Counter.Add(ref lostEvents);
        }
        slots[(first + count) % slots.Length] = entry.AssignSequence(++sequence);
        count++;
    }

    public int Read(Span<LogEvent> target)
    {
        access.Verify();
        var length = Math.Min(target.Length, count);
        for (var index = 0; index < length; index++)
        {
            target[index] = slots[first];
            first = (first + 1) % slots.Length;
        }
        count -= length;
        return length;
    }

    public IRouteEventSink CreateRoute(uint channel, Role role) =>
        new EventRoute(this, channel, role);

    public void BeginEnd(ErrorCode reason, FailureCategory? cause)
    {
        endReason = reason;
        failure = cause;
    }

    public void FinishEnd()
    {
        Append(
            new LogEvent(
                LogEventKind.TransportEnd,
                failure == null ? LogSeverity.Information : LogSeverity.Warning,
                reason: endReason,
                failure: failure
            )
        );
        hasEnded = true;
    }
}
