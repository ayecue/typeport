#nullable enable
namespace Typeport.Duplex.Strategy;

public sealed class SnapshotStats
{
    internal SnapshotStats() { }

    internal SnapshotStats Copy() => (SnapshotStats)MemberwiseClone();

    public int PendingKeys { get; internal set; }
    public int PendingBytes { get; internal set; }
    public long Replaced { get; internal set; }
    public long Expired { get; internal set; }
    public long Invalidated { get; internal set; }
    public long Committed { get; internal set; }
}
