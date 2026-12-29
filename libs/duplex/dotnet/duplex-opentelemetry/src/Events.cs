#nullable enable
using System;
using System.Diagnostics;
using Typeport.Duplex.Diagnostics.Events;

namespace Typeport.Duplex.OpenTelemetry;

public static class LogEventExtensions
{
    /// <summary>Attach only entries relevant to this activity. A transport's log can cover many concurrent requests.</summary>
    public static void AddLogEvent(this Activity? activity, in LogEvent entry)
    {
        if (activity?.IsAllDataRequested != true)
            return;

        var tags = new ActivityTagsCollection
        {
            {
                DuplexTelemetry.Scope + ".level",
                entry.Severity == LogSeverity.Warning ? "warning" : "information"
            },
        };
        if (entry.Role is Role.Client or Role.Provider)
            tags.Add(DuplexTelemetry.GetRoleTag(entry.Role.Value));
        if (AttributeFormatter.GetReason(entry.Reason) is string reason)
            tags.Add(DuplexTelemetry.Scope + ".reason", reason);
        if (AttributeFormatter.GetFailureCategory(entry.Failure) is string category)
            tags.Add(DuplexTelemetry.Scope + ".failure_category", category);
        if (AttributeFormatter.GetHandshakeState(entry.HandshakeState) is string handshakeState)
            tags.Add(DuplexTelemetry.Scope + ".handshake_state", handshakeState);

        activity.AddEvent(
            new ActivityEvent(DuplexTelemetry.Scope + "." + GetEventName(entry), tags: tags)
        );
    }

    private static string GetEventName(in LogEvent entry) =>
        entry.Kind switch
        {
            LogEventKind.SessionActivation => "session_activated",
            LogEventKind.SessionEnd => "session_ended",
            LogEventKind.ChannelClosure when entry.Severity == LogSeverity.Warning =>
                "channel_closed_for_overload",
            LogEventKind.ChannelClosure => "channel_closed",
            LogEventKind.HandshakeFailure => "handshake_failure",
            LogEventKind.HandshakeRefusal => "handshake_refused",
            LogEventKind.HealthDegradation => "health_unhealthy",
            LogEventKind.HealthRecovery => "health_recovered",
            LogEventKind.TransportEnd
                when entry.Reason == ErrorCode.ClosedChannel && entry.Failure == null =>
                "transport_ended",
            LogEventKind.TransportEnd => "transport_error",
            _ => throw new ArgumentOutOfRangeException(nameof(entry)),
        };
}
