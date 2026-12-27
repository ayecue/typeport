using System;
using System.Globalization;
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;

namespace Typeport.Duplex.Example.Export;

/// <summary>Turns a batch into lines on the export thread.</summary>
public static class BatchFormatter
{
    public static void Format(ExportBatch batch, Action<string> write)
    {
        foreach (ref readonly var sample in batch.Transports)
        {
            if (sample.Metrics is { } metrics)
                write(FormatTransport(sample.Id, metrics));
            foreach (ref readonly var entry in batch.GetEvents(sample))
                write(FormatEvent(sample.Id, entry));
            if (sample.LostEvents == null && sample.Metrics?.Previous == null)
                write(
                    FormatInvariant(
                        $"transport {sample.Id}: metrics only (logging disabled or log already assigned)"
                    )
                );
            else if (sample.LostEvents > 0)
                write(FormatInvariant($"transport {sample.Id}: {sample.LostEvents} events lost"));
        }
        foreach (ref readonly var sample in batch.Channels)
            write(FormatChannel(sample.Id, sample.Metrics));
        if (batch.SkippedTicks > 0)
            write(
                FormatInvariant(
                    $"batch {batch.Sequence}: total skipped ticks: {batch.SkippedTicks}"
                )
            );
    }

    private static string FormatTransport(int id, in MetricsDelta<TransportMetrics> metrics)
    {
        var counters = metrics.Current.Counters;
        var line = FormatInvariant(
            $"transport {id}: {metrics.Current.Phase}, received {counters.BytesReceived} bytes, submitted {counters.BytesSubmitted} bytes"
        );
        if (metrics.Current.Gauges is { } gauges)
            line += FormatInvariant(
                $", {gauges.OrderedBytes + gauges.StrategyBytes} bytes queued, waiting: {gauges.IsWaitingForCapacity}"
            );
        if (GetReceiveRate(metrics) is { } rate)
            line += FormatInvariant($", {rate:0} bytes/s received");
        return metrics.Current.EndReason is { } reason
            ? line
                + FormatInvariant($", ended: {reason} ({FormatFailure(metrics.Current.Failure)})")
            : line;
    }

    /// <summary>Returns null without an earlier sample, or if a counter has reached its maximum.</summary>
    private static double? GetReceiveRate(in MetricsDelta<TransportMetrics> metrics)
    {
        if (metrics.Previous == null || metrics.ElapsedMilliseconds <= 0)
            return null;
        if (metrics.Current.Counters.IsSaturated)
            return null;
        var bytes =
            metrics.Current.Counters.BytesReceived - metrics.Previous.Value.Counters.BytesReceived;
        return bytes * 1000.0 / metrics.ElapsedMilliseconds;
    }

    private static string FormatChannel(int id, in MetricsDelta<ChannelMetrics> metrics)
    {
        var counters = metrics.Current.Counters;
        return FormatInvariant(
            $"channel {id}: {metrics.Current.Phase}, {counters.SessionsStarted} sessions, {counters.OverloadReturns} overloads, {counters.InvalidNotifications} invalid notifications"
        );
    }

    private static string FormatEvent(int id, in LogEvent entry)
    {
        var line = FormatInvariant(
            $"transport {id}: [{entry.Severity}] #{entry.Sequence} {entry.Kind}"
        );
        if (entry.Channel is { } channel)
            line += FormatInvariant($", channel {channel} as {entry.Role}");
        if (entry.Session is { } session)
            line += FormatInvariant($", session {session}");
        if (entry.Reason is { } reason)
            line += FormatInvariant($", {reason}");
        return entry.Failure == null ? line : line + $" ({FormatFailure(entry.Failure)})";
    }

    private static string FormatFailure(FailureCategory? failure) =>
        failure?.ToString() ?? "no known failure";

    private static string FormatInvariant(FormattableString text) =>
        text.ToString(CultureInfo.InvariantCulture);
}
