using System;
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;

namespace Typeport.Duplex.Example.Export;

/// <summary>One group of samples in fixed storage. References no live transport or channel.</summary>
public sealed class ExportBatch
{
    public const int MaxTransports = 32;

    public const int MaxChannels = 32;

    public const int MaxEventsPerTransport = 16;

    private readonly TransportSample[] transports = new TransportSample[MaxTransports];
    private readonly ChannelSample[] channels = new ChannelSample[MaxChannels];
    private readonly LogEvent[] events = new LogEvent[MaxTransports * MaxEventsPerTransport];
    private int transportCount;
    private int channelCount;
    private int eventCount;

    internal ExportBatch() { }

    /// <summary>The hub's clock, in milliseconds.</summary>
    public long Time { get; private set; }

    /// <summary>Counts the sampler's batches from 1.</summary>
    public long Sequence { get; private set; }

    /// <summary>Cumulative ticks skipped by this sampler since its creation.</summary>
    public long SkippedTicks { get; private set; }

    public ReadOnlySpan<TransportSample> Transports => transports.AsSpan(0, transportCount);

    public ReadOnlySpan<ChannelSample> Channels => channels.AsSpan(0, channelCount);

    public ReadOnlySpan<LogEvent> GetEvents(in TransportSample sample) =>
        events.AsSpan(sample.FirstEvent, sample.EventCount);

    internal void Begin(long time, long sequence, long skippedTicks)
    {
        Clear();
        Time = time;
        Sequence = sequence;
        SkippedTicks = skippedTicks;
    }

    internal void Add(int id, in MetricsDelta<TransportMetrics>? metrics, LogReader? log)
    {
        var count = log?.Read(events.AsSpan(eventCount, MaxEventsPerTransport)) ?? 0;
        transports[transportCount++] = new TransportSample(id, metrics, log, eventCount, count);
        eventCount += count;
    }

    internal void Add(int id, in MetricsDelta<ChannelMetrics> metrics) =>
        channels[channelCount++] = new ChannelSample(id, metrics);

    internal void Clear() => transportCount = channelCount = eventCount = 0;
}
