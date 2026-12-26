#nullable enable
namespace Typeport.Duplex.Strategy;

public readonly struct SnapshotLimits
{
    public SnapshotLimits(int keys, int bytes, int updateBytes)
    {
        Keys = keys;
        Bytes = bytes;
        UpdateBytes = updateBytes;
    }

    public int Keys { get; }
    public int Bytes { get; }
    public int UpdateBytes { get; }

    internal bool IsValid =>
        Keys > 0
        && UpdateBytes > 0
        && UpdateBytes <= Bytes
        && Bytes < DeliveryLimits.MaxBufferedBytes;

    internal bool Accepts(SnapshotOptions options)
    {
        var local = options.Limits;
        return local.IsValid
            && local.Keys <= Keys
            && local.Bytes <= Bytes
            && local.UpdateBytes <= UpdateBytes
            && options.MaxAge > 0
            && !(options.Interval <= 0);
    }
}
