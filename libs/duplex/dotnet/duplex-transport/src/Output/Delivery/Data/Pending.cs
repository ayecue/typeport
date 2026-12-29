#nullable enable
namespace Typeport.Duplex.Internal.Network;

internal sealed class PendingDelivery
{
    public readonly StrategyBinding Binding;
    public readonly uint Key;
    public readonly byte[] Bytes;

    public long? OrderedEnd;

    public PendingDelivery(StrategyBinding binding, uint key, byte[] bytes)
    {
        Binding = binding;
        Key = key;
        Bytes = bytes;
    }

    public bool IsBlockedByOrderedOutput(long offset, int orderedBytes)
    {
        // The outstanding distance is bounded by the outbox even when the counter wraps.
        OrderedEnd ??= unchecked(offset + orderedBytes);
        return unchecked(OrderedEnd.Value - offset) > 0;
    }
}
