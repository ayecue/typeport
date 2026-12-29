#nullable enable
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Diagnostics.Channel;

internal sealed class ChannelRecorder : IChannelObserver
{
    private readonly GaugeAccess<ChannelOccupancy> access;
    private ChannelCounters counters;
    private Health health;
    private ChannelGauges? snapshot;
    private ErrorCode? closeReason;

    // Box once at teardown to publish the complete snapshot with one volatile write.
    private volatile object? final;

    public ChannelRecorder(GaugeAccess<ChannelOccupancy> access)
    {
        this.access = access;
        Reader = new ChannelMetricsReader(this);
    }

    public ChannelMetricsReader Reader { get; }

    public bool BelongsTo(Hub hub) => access.Owner.BelongsTo(hub);

    public ChannelMetrics Read(bool isDetailed)
    {
        if (final is ChannelMetrics sample)
            return sample;
        access.Owner.Verify();
        // Another thread passes the check once the channel has closed and was collected.
        if (final is ChannelMetrics finalMetrics)
            return finalMetrics;
        if (snapshot != null)
            return Create(
                access.Owner.IsAlive ? ChannelPhase.EndTransition : ChannelPhase.Detached,
                snapshot
            );
        return access.Read(isDetailed) is { } occupancy
            ? Create(ChannelPhase.Active, new ChannelGauges(occupancy, health))
            : Create(ChannelPhase.Detached, null);
    }

    public void RecordSessionStart()
    {
        health = Health.Healthy;
        counters.AddSessionStart();
    }

    public void RecordSessionEnd()
    {
        health = Health.Healthy;
        counters.AddSessionEnd();
    }

    public void RecordHealth(Health health) => this.health = health;

    public void RecordOverload(object rejection)
    {
        if (RejectionTable.TryClaim(rejection))
            counters.AddOverloadReturn();
    }

    public void RecordInvalidNotification() => counters.AddInvalidNotification();

    public void BeginClose(ErrorCode reason, bool isLocal, in ChannelOccupancy occupancy)
    {
        snapshot = new ChannelGauges(occupancy, health);
        closeReason = reason;
        if (isLocal && reason == ErrorCode.Overload)
            counters.AddOverloadClose();
    }

    public void FinishClose() => final = Create(ChannelPhase.End, snapshot);

    private ChannelMetrics Create(ChannelPhase phase, ChannelGauges? gauges) =>
        new ChannelMetrics(phase, counters, gauges, closeReason);
}
