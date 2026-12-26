#nullable enable
using Typeport.Duplex.Internal.Diagnostics.Network;

namespace Typeport.Duplex.Diagnostics.Network;

/// <summary>Totals since the creation of the transport. Each stops at <see cref="long.MaxValue"/>.</summary>
public struct TransportCounters
{
    private readonly bool tracksCompletion;
    private readonly bool hasFailureReports;
    private long recordsReceived;
    private long bytesReceived;
    private long recordsSubmitted;
    private long bytesSubmitted;
    private long recordsCompleted;
    private long submissionFailures;
    private long invalidBatches;
    private long malformedSlices;
    private long unroutedSlices;
    private long capacityRequests;
    private long readPauses;

    internal TransportCounters(bool tracksCompletion, bool hasFailureReports)
        : this()
    {
        this.tracksCompletion = tracksCompletion;
        this.hasFailureReports = hasFailureReports;
    }

    /// <summary>Includes security handshakes and invalid input.</summary>
    public readonly long RecordsReceived => recordsReceived;

    /// <summary>Excludes the driver's framing.</summary>
    public readonly long BytesReceived => bytesReceived;

    /// <summary>Includes failed attempts and security handshakes.</summary>
    public readonly long RecordsSubmitted => recordsSubmitted;

    /// <summary>Counts sealed records, without the driver's framing.</summary>
    public readonly long BytesSubmitted => bytesSubmitted;

    /// <summary>Submitted records that the driver has finished writing. Null unless it tracks completion.</summary>
    public readonly long? RecordsCompleted => tracksCompletion ? recordsCompleted : null;

    /// <summary>Null unless the driver implements <see cref="IFailureReports"/>. Excludes failed flushes.</summary>
    public readonly long? SubmissionFailures => hasFailureReports ? submissionFailures : null;

    /// <summary>Slices before the invalid part may have been delivered.</summary>
    public readonly long InvalidBatches => invalidBatches;

    public readonly long MalformedSlices => malformedSlices;

    /// <summary>Slices with an unknown alias or without a local channel.</summary>
    public readonly long UnroutedSlices => unroutedSlices;

    /// <summary>Counts blocked output. More blocked writers and timed retries continue the same request.</summary>
    public readonly long CapacityRequests => capacityRequests;

    /// <summary>A driver without <see cref="IReadControl"/> continues to read.</summary>
    public readonly long ReadPauses => readPauses;

    /// <summary>At least one total has reached its maximum, so no rate can be derived from it.</summary>
    public readonly bool IsSaturated =>
        recordsReceived == Counter.Limit
        || bytesReceived == Counter.Limit
        || recordsSubmitted == Counter.Limit
        || bytesSubmitted == Counter.Limit
        || recordsCompleted == Counter.Limit
        || submissionFailures == Counter.Limit
        || invalidBatches == Counter.Limit
        || malformedSlices == Counter.Limit
        || unroutedSlices == Counter.Limit
        || capacityRequests == Counter.Limit
        || readPauses == Counter.Limit;

    internal void AddReceived(long bytes)
    {
        Counter.Add(ref recordsReceived);
        Counter.Add(ref bytesReceived, bytes);
    }

    internal void AddSubmitted(long bytes)
    {
        Counter.Add(ref recordsSubmitted);
        Counter.Add(ref bytesSubmitted, bytes);
    }

    internal void AddCompleted() => Counter.Add(ref recordsCompleted);

    internal void AddSubmissionFailure() => Counter.Add(ref submissionFailures);

    internal void AddInvalidBatch() => Counter.Add(ref invalidBatches);

    internal void AddMalformedSlice() => Counter.Add(ref malformedSlices);

    internal void AddUnroutedSlice() => Counter.Add(ref unroutedSlices);

    internal void AddCapacityRequest() => Counter.Add(ref capacityRequests);

    internal void AddReadPause() => Counter.Add(ref readPauses);
}
