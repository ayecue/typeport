namespace Typeport.Duplex;

/// <summary>Capacity for a single record including protection bytes, excluding driver framing.</summary>
public interface IRecordCapacity
{
    RecordCapacity RecordCapacity { get; }
}

public readonly struct RecordCapacity
{
    public RecordCapacity(long available, long limit)
    {
        Available = available;
        Limit = limit;
    }

    public long Available { get; }

    public long Limit { get; }
}
