#nullable enable
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Network;

/// <summary>Exists only if the options select an observer.</summary>
internal sealed class TransportPublisher
{
    private readonly Hub hub;

    public TransportPublisher(Hub hub, ITransportObserver observer)
    {
        this.hub = hub;
        Observer = observer;
    }

    public ITransportObserver Observer { get; }

    public void RecordReceived(long bytes)
    {
        using var scope = new ObservationScope(hub);
        Observer.RecordReceived(bytes);
    }

    public void RecordSubmitted(long bytes)
    {
        using var scope = new ObservationScope(hub);
        Observer.RecordSubmitted(bytes);
    }

    public void RecordCompleted()
    {
        using var scope = new ObservationScope(hub);
        Observer.RecordCompleted();
    }

    public void RecordInvalidBatch()
    {
        using var scope = new ObservationScope(hub);
        Observer.RecordInvalidBatch();
    }

    public void RecordMalformedSlice()
    {
        using var scope = new ObservationScope(hub);
        Observer.RecordMalformedSlice();
    }

    public void RecordUnroutedSlice()
    {
        using var scope = new ObservationScope(hub);
        Observer.RecordUnroutedSlice();
    }

    public void RecordCapacityRequest()
    {
        using var scope = new ObservationScope(hub);
        Observer.RecordCapacityRequest();
    }

    public void RecordReadPause()
    {
        using var scope = new ObservationScope(hub);
        Observer.RecordReadPause();
    }

    public void RecordDriverBytes(long bytes)
    {
        using var scope = new ObservationScope(hub);
        Observer.RecordDriverBytes(bytes);
    }

    public void BeginEnd(
        ErrorCode reason,
        FailureCategory? failure,
        in TransportOccupancy occupancy
    )
    {
        using var scope = new ObservationScope(hub);
        Observer.BeginEnd(reason, failure, occupancy);
    }

    public void FinishEnd()
    {
        using var scope = new ObservationScope(hub);
        Observer.FinishEnd();
    }
}
