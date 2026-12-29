using System;
using System.Threading;
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;

namespace Typeport.Duplex.Example.Export;

/// <summary>
/// Copies the metrics and logs of one hub's transports into batches for the worker. Use it on the hub's owner, outside
/// the callbacks of channels and drivers.
/// </summary>
public sealed class ExportSampler
{
    private const int DefaultCapacity = 1024;

    private readonly Hub hub;
    private readonly ExportSlot slot;
    private readonly SampleRotation<TransportEntry> transports;
    private readonly SampleRotation<ChannelEntry> channels;
    private IDisposable? timer;
    private int lastId;
    private long sequence;
    private long skippedTicks;
    private volatile bool isStopped;

    /// <param name="capacity">The most transports, and the most channels, registered at a time.</param>
    public ExportSampler(Hub hub, ExportSlot slot, int capacity = DefaultCapacity)
    {
        if (capacity < 1)
            throw new ArgumentOutOfRangeException(nameof(capacity));
        this.hub = hub;
        this.slot = slot;
        transports = new SampleRotation<TransportEntry>(capacity, ExportBatch.MaxTransports);
        channels = new SampleRotation<ChannelEntry>(capacity, ExportBatch.MaxChannels);
    }

    /// <summary>Cumulative since the sampler was created, including attempts off the owner.</summary>
    public long SkippedTicks => Interlocked.Read(ref skippedTicks);

    /// <summary>Every registered transport and channel has ended, and its final sample was submitted.</summary>
    public bool IsDrained => transports.Entries.Count == 0 && channels.Entries.Count == 0;

    /// <summary>
    /// Takes the transport's log reader if available. Returns null without a readable source, on the wrong hub
    /// or thread, or when the sampler or worker cannot accept a registration.
    /// </summary>
    public int? TryRegister(Transport transport)
    {
        if (!CanRegister() || transport.Hub != hub || !transports.HasRemainingCapacity)
            return null;
        transport.TryGetMetrics(out var metrics);
        transport.TryTakeLogReader(out var log);
        if (metrics == null && log == null)
            return null;
        transports.Add(new TransportEntry(++lastId, transport, metrics, log));
        return lastId;
    }

    /// <summary>Returns the channel's ID, or null on the wrong hub or thread or if registration is unavailable.</summary>
    public int? TryRegister(ChannelMetricsReader channel)
    {
        if (!CanRegister() || !channel.BelongsTo(hub) || !channels.HasRemainingCapacity)
            return null;
        channels.Add(new ChannelEntry(++lastId, channel));
        return lastId;
    }

    /// <summary>Samples on a timer of the hub. A game can call <see cref="Sample"/> after its turn instead.</summary>
    public void Start(int intervalMilliseconds = 1000)
    {
        if (intervalMilliseconds < 1)
            throw new ArgumentOutOfRangeException(nameof(intervalMilliseconds));
        VerifyOwner();
        if (isStopped || timer != null)
            throw new InvalidOperationException("The sampler has already started or stopped");
        Schedule(intervalMilliseconds);
    }

    /// <summary>
    /// Submits one batch. Off the owner or without credit, counts a skipped tick without reading the logs.
    /// </summary>
    public void Sample()
    {
        if (isStopped)
            return;
        var batch = hub.IsCurrent ? slot.TryReserve() : null;
        if (batch == null)
        {
            Interlocked.Increment(ref skippedTicks);
            return;
        }
        long time;
        try
        {
            time = hub.Now;
        }
        catch (Exception)
        {
            // An application clock can fail before any cursor has moved.
            slot.Cancel();
            Interlocked.Increment(ref skippedTicks);
            return;
        }
        try
        {
            batch.Begin(time, ++sequence, SkippedTicks);
            transports.Capture(batch, time);
            channels.Capture(batch, time);
        }
        finally
        {
            // Once capture starts the batch can contain events already removed from a log.
            slot.Submit();
        }
    }

    /// <summary>
    /// Attempts a last batch and releases every registration, without waiting for the worker. To export more than one
    /// batch, sample until <see cref="IsDrained"/> or a deadline first.
    /// </summary>
    public StopReport Stop()
    {
        VerifyOwner();
        if (isStopped)
            throw new InvalidOperationException("The sampler has already stopped");
        Sample();
        isStopped = true;
        timer?.Dispose();
        long unreadEvents = 0;
        foreach (var entry in transports.Entries)
            unreadEvents += entry.UnreadEvents;
        var report = new StopReport(
            transports.Entries.Count,
            channels.Entries.Count,
            unreadEvents,
            SkippedTicks,
            slot.IsSubmitted
        );
        transports.Clear();
        channels.Clear();
        slot.Release();
        return report;
    }

    private bool CanRegister() => hub.IsCurrent && !isStopped && slot.CanRegister;

    private void VerifyOwner()
    {
        if (!hub.IsCurrent)
            throw new InvalidOperationException("Run the sampler on its hub's owner");
    }

    /// <summary>Starts each interval after the last sample, so a late hub never catches up with a burst.</summary>
    private void Schedule(int interval) =>
        timer = hub.Schedule(
            interval,
            () =>
            {
                Sample();
                if (!isStopped)
                    Schedule(interval);
            }
        );
}
