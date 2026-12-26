using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests;

internal sealed class SubmissionObserver : ITransportObserver
{
    public List<long> Submitted { get; } = [];
    public int Completed { get; private set; }

    public void RecordSubmitted(long bytes) => Submitted.Add(bytes);

    public void RecordCompleted() => Completed++;

    public void RecordReceived(long bytes) { }

    public void RecordInvalidBatch() { }

    public void RecordMalformedSlice() { }

    public void RecordUnroutedSlice() { }

    public void RecordCapacityRequest() { }

    public void RecordReadPause() { }

    public void RecordDriverBytes(long bytes) { }

    public void BeginEnd(
        ErrorCode reason,
        FailureCategory? failure,
        in TransportOccupancy occupancy
    ) { }

    public void FinishEnd() { }
}
