#nullable enable
namespace Typeport.Duplex.Strategy;

public enum Disposition
{
    Refuse,
    Insert,
    Replace,
}

public readonly struct Proposal
{
    private Proposal(Disposition kind, object? handle, long deadline, long expires)
    {
        Kind = kind;
        Handle = handle;
        Deadline = deadline;
        Expires = expires;
    }

    public Disposition Kind { get; }
    public object? Handle { get; }
    public long Deadline { get; }
    public long Expires { get; }

    public static Proposal Insert(long deadline, long expires) =>
        new Proposal(Disposition.Insert, null, deadline, expires);

    public static Proposal Replace(object handle, long expires) =>
        new Proposal(Disposition.Replace, handle, long.MaxValue, expires);

    public static Proposal Refuse() => default;
}
