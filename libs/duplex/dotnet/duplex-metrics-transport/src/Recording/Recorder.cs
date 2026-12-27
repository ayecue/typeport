#nullable enable
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Diagnostics.Network;

internal sealed class TransportRecorder : ITransportObserver
{
    private readonly GaugeAccess<TransportOccupancy> access;
    private TransportCounters counters;
    private TransportGauges? snapshot;
    private long? lastDriverBytes;
    private ErrorCode? endReason;
    private FailureCategory? failure;

    // Box once at teardown to publish the complete snapshot with one volatile write.
    private volatile object? final;

    public TransportRecorder(
        GaugeAccess<TransportOccupancy> access,
        bool tracksCompletion,
        bool reportsFailures
    )
    {
        this.access = access;
        counters = new TransportCounters(tracksCompletion, reportsFailures);
        Reader = new TransportMetricsReader(this);
    }

    public TransportMetricsReader Reader { get; }

    public TransportMetrics Read()
    {
        if (final is TransportMetrics sample)
            return sample;
        access.Owner.Verify();
        // Another thread passes the check as soon as the end is published.
        if (final is TransportMetrics finalMetrics)
            return finalMetrics;
        if (snapshot != null)
            return Create(
                access.Owner.IsAlive ? TransportPhase.EndTransition : TransportPhase.Detached,
                snapshot
            );
        return access.Read(false) is { } occupancy
            ? Create(TransportPhase.Active, new TransportGauges(occupancy, lastDriverBytes))
            : Create(TransportPhase.Detached, null);
    }

    public void RecordReceived(long bytes) => counters.AddReceived(bytes);

    public void RecordSubmitted(long bytes) => counters.AddSubmitted(bytes);

    public void RecordCompleted() => counters.AddCompleted();

    public void RecordInvalidBatch() => counters.AddInvalidBatch();

    public void RecordMalformedSlice() => counters.AddMalformedSlice();

    public void RecordUnroutedSlice() => counters.AddUnroutedSlice();

    public void RecordCapacityRequest() => counters.AddCapacityRequest();

    public void RecordReadPause() => counters.AddReadPause();

    public void RecordDriverBytes(long bytes) => lastDriverBytes = bytes;

    public void BeginEnd(
        ErrorCode reason,
        FailureCategory? failure,
        in TransportOccupancy occupancy
    )
    {
        snapshot = new TransportGauges(occupancy, lastDriverBytes);
        endReason = reason;
        this.failure = failure;
        // A driver that tracks completion can also fail to write without a submitted record.
        if (failure == FailureCategory.Write && occupancy.IsSubmissionPending != false)
            counters.AddSubmissionFailure();
    }

    public void FinishEnd() => final = Create(TransportPhase.End, snapshot);

    private TransportMetrics Create(TransportPhase phase, TransportGauges? gauges) =>
        new TransportMetrics(phase, counters, gauges, endReason, failure);
}
