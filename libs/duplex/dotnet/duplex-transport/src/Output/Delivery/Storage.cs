#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class DeliveryStorage
{
    private readonly Dictionary<object, PendingDelivery> frames = new();

    public int PendingBytes { get; private set; }

    public bool TryGet(object handle, out PendingDelivery frame) =>
        frames.TryGetValue(handle, out frame!);

    public bool HasPending(IDeliveryStrategy strategy)
    {
        foreach (var frame in frames.Values)
            if (ReferenceEquals(frame.Binding.Strategy, strategy))
                return true;
        return false;
    }

    public void Store(object handle, PendingDelivery frame, object? previous)
    {
        if (previous != null)
            Remove(previous);
        frames.Add(handle, frame);
        PendingBytes += frame.Bytes.Length;
    }

    public void Remove(object handle)
    {
        PendingBytes -= frames[handle].Bytes.Length;
        frames.Remove(handle);
    }

    public void AdvanceBoundary(SliceRoute route, int bytes)
    {
        foreach (var frame in frames.Values)
            if (frame.Binding.Route.Equals(route))
                frame.OrderedEnd += bytes;
    }

    public void Release(SliceRoute route)
    {
        var discards = new List<object>();
        foreach (var pair in frames)
            if (pair.Value.Binding.Route.Equals(route))
                discards.Add(pair.Key);
        foreach (var id in discards)
            Remove(id);
    }

    public void Clear()
    {
        frames.Clear();
        PendingBytes = 0;
    }
}
