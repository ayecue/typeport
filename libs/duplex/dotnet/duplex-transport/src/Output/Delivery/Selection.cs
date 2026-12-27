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
            StrategyBinding? target = null;
            var size = 0;
            var count = 0;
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
                    // A replacement session can reuse all the numeric route fields during Select.
                    if (target != null && (target.IsReleased || !target.Route.Equals(route)))
                        return Selection.Blocked;
                    if (size > 0 && size + frame.Bytes.Length > budget)
                        return Selection.Full;
                    if (getOutput(route) is Outbox output)
                    {
                        if (target == null)
                        {
                            if (
                                frame.IsBlockedByOrderedOutput(
                                    output.OrderedOffset,
                                    output.OrderedBytes
                                ) || output.IsDeliveryBlocked
                            )
                                return Selection.Blocked;
                        }
                        // An ordered write between calls to include ends the contiguous selection.
                        else if (output.OrderedBytes > 0)
                            return Selection.Full;
                    }
                    target ??= frame.Binding;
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
