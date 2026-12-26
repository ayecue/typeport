#nullable enable
namespace Typeport.Duplex.Strategy;

public readonly struct PendingUpdate
{
    public PendingUpdate(object handle, int bytes, bool eligible)
    {
        Handle = handle;
        Bytes = bytes;
        Eligible = eligible;
    }

    public object Handle { get; }
    public int Bytes { get; }
    public bool Eligible { get; }
}

public readonly struct Update
{
    public Update(
        uint key,
        int bytes,
        long now,
        int? interval,
        int maxAge,
        long deadline,
        PendingUpdate? previous
    )
    {
        Key = key;
        Bytes = bytes;
        Now = now;
        Interval = interval;
        MaxAge = maxAge;
        Deadline = deadline;
        Previous = previous;
    }

    public uint Key { get; }
    public int Bytes { get; }
    public long Now { get; }
    public int? Interval { get; }
    public int MaxAge { get; }
    public long Deadline { get; }
    public PendingUpdate? Previous { get; }
}
