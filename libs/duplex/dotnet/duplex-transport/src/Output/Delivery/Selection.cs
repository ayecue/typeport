#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class DeliverySelection
{
    private readonly DeliveryStorage storage;
    private int cursor;

    public DeliverySelection(DeliveryStorage storage) => this.storage = storage;

    public IDeliveryStrategy? Select(
        IReadOnlyList<IDeliveryStrategy> strategies,
        int budget,
        Func<SliceRoute, Outbox?> getOutput,
        Action<SliceRoute, byte[]> append,
        out long previousDeadline
    )
    {
        for (var offset = 0; offset < strategies.Count; offset++)
        {
            var index = (cursor + offset) % strategies.Count;
            var strategy = strategies[index];
            if (!strategy.IsReady)
                continue;
            previousDeadline = strategy.Deadline;
            SliceRoute? target = null;
            var size = 0;
            var count = 0;
            var single = false;
            var active = true;
            try
            {
                strategy.Select(id =>
                {
                    if (!active || count >= 1024)
                        return Selection.Full;
                    if (!storage.TryGet(id, out var frame) || frame.Binding.Strategy != strategy)
                        return Selection.Blocked;
                    var route = frame.Binding.Route;
                    if (target != null && !target.Value.Equals(route))
                        return Selection.Blocked;
                    if (single || (size > 0 && size + frame.Bytes.Length > budget))
                        return Selection.Full;
                    if (target == null && getOutput(route) is Outbox output)
                    {
                        frame.OrderedEnd ??= output.Sent + output.Frames.Size - output.UnsentStart;
                        if (output.NextPieceStart != null || output.Sent < frame.OrderedEnd)
                            return Selection.Blocked;
                        single = true;
                    }
                    target = route;
                    size += frame.Bytes.Length;
                    count++;
                    storage.Remove(id);
                    append(route, frame.Bytes);
                    return Selection.Accepted;
                });
            }
            catch
            {
                cursor = (index + 1) % strategies.Count;
                throw;
            }
            finally
            {
                active = false;
                if (target != null)
                    storage.AdvanceBoundary(target.Value, size);
            }
            if (target == null)
                continue;
            cursor = (index + 1) % strategies.Count;
            return strategy;
        }
        previousDeadline = long.MaxValue;
        return null;
    }
}
