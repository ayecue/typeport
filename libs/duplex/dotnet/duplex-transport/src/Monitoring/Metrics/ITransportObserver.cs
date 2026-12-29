#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>
/// Receives the facts of one transport on the hub's owner. Every method must be a bounded local update that neither
/// throws, runs application code nor uses the hub.
/// </summary>
public interface ITransportObserver
{
    /// <param name="bytes">Without the driver's framing.</param>
    void RecordReceived(long bytes);

    /// <summary>Precedes the driver's attempt, which can fail.</summary>
    /// <param name="bytes">The sealed record without the driver's framing.</param>
    void RecordSubmitted(long bytes);

    /// <summary>The driver has finished writing one submitted record. Requires a driver that tracks completion.</summary>
    void RecordCompleted();

    void RecordInvalidBatch();

    void RecordMalformedSlice();

    void RecordUnroutedSlice();

    void RecordCapacityRequest();

    void RecordReadPause();

    /// <summary>The driver's queue, which the transport reads for its own capacity checks.</summary>
    void RecordDriverBytes(long bytes);

    /// <param name="occupancy">From before the cleanup, which can still record further facts.</param>
    void BeginEnd(ErrorCode reason, FailureCategory? failure, in TransportOccupancy occupancy);

    void FinishEnd();
}
