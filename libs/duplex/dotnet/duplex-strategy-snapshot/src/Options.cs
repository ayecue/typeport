#nullable enable
namespace Typeport.Duplex.Strategy;

public readonly struct SnapshotOptions
{
    public SnapshotOptions(SnapshotLimits limits, int maxAge, int? interval = null)
    {
        Limits = limits;
        MaxAge = maxAge;
        Interval = interval;
    }

    public SnapshotLimits Limits { get; }
    public int MaxAge { get; }
    public int? Interval { get; }
}
