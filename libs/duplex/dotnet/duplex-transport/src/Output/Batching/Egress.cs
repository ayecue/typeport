#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class Egress
{
    internal int PendingBytes => pendingBytes;
    private bool preferOrdered;

    private readonly Dictionary<ulong, Outbox> outboxes = new Dictionary<ulong, Outbox>();
    private readonly List<Outbox> readyOutboxes = new List<Outbox>();
    private readonly List<Outbox> selected = new(1);
    private List<Outbox>? planned;
    private readonly BatchEncoding encoding;
    private readonly IOrderedPlanner<SliceRoute> planner =
        new Strategy.Batch.BatchPlanner<SliceRoute>();
    private int pendingBytes;
    private Outbox? currentOutbox;
    private SliceRoute currentRoute;
    private bool isEncoding;
    private int frameStart;
    private long maxFrameLength = long.MaxValue;

    public OutboundAliasTable Aliases { get; } = new OutboundAliasTable();

    public Egress() => encoding = new BatchEncoding(Aliases);

    public bool IsFull => pendingBytes >= planner.TargetBytes;

    public bool IsEmpty => pendingBytes == 0;

    public bool IsEncoding() => isEncoding;

    private Outbox GetOutbox(ulong peer)
    {
        if (!outboxes.TryGetValue(peer, out var outbox))
        {
            outbox = new Outbox();
            outboxes.Add(peer, outbox);
        }
        return outbox;
    }

    public FrameEncoder Begin(SliceRoute route, ushort minor, long maxFrame)
    {
        if (IsEncoding())
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        if (currentOutbox == null || !currentRoute.Equals(route))
        {
            currentOutbox = GetOutbox(route.PeerKey);
            currentRoute = route;
        }
        isEncoding = true;
        var outbox = currentOutbox;
        frameStart = outbox.Frames.Size;
        maxFrameLength = maxFrame;
        outbox.Encoder.Minor = minor;
        outbox.Encoder.LastFrameStart = null;
        outbox.Encoder.Validate(false, long.MaxValue);
        return outbox.Encoder;
    }

    public void CancelFrame()
    {
        if (isEncoding)
            currentOutbox!.Frames.Truncate(frameStart);
        isEncoding = false;
    }

    public bool CommitFrame()
    {
        if (!isEncoding)
            return false;
        isEncoding = false;
        var outbox = currentOutbox!;
        var frames = outbox.Frames;
        var start = frameStart;
        var frameLength = frames.Size - start;
        if (frameLength > maxFrameLength)
        {
            frames.Truncate(start);
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        }
        var last = outbox.Encoder.LastFrameStart;
        if (last == null || last < start || frameLength <= 0)
        {
            frames.Truncate(start);
            return false;
        }
        MarkReady(outbox);
        outbox.Append(currentRoute, frames.Size, last.Value);
        pendingBytes += frameLength;
        return true;
    }

    private void MarkReady(Outbox outbox)
    {
        if (outbox.IsReady)
            return;
        outbox.IsReady = true;
        readyOutboxes.Add(outbox);
    }

    public bool HasDeferredRecord => planned != null;

    public void SelectDelivery(DeliveryRegistry delivery)
    {
        if (
            planned != null
            || selected.Count != 0
            || !delivery.IsReady
            || (preferOrdered && !IsEmpty)
        )
            return;
        try
        {
            delivery.Select(
                planner.TargetBytes,
                route =>
                    outboxes.TryGetValue(route.PeerKey, out var outbox) && !outbox.IsEmpty
                        ? outbox
                        : null,
                AppendDelivery
            );
        }
        catch
        {
            // Accepted frames are already ordered, even if the strategy failed afterwards.
            selected.Clear();
            preferOrdered = true;
            throw;
        }
    }

    private void AppendDelivery(SliceRoute route, byte[] frame)
    {
        var target = GetOutbox(route.PeerKey);
        var first = selected.Count == 0;
        if (first)
        {
            selected.Add(target);
            MarkReady(target);
        }
        if (first && !target.IsEmpty)
            target.Prepend(route, frame);
        else
        {
            var start = target.Frames.Size;
            target.Frames.WriteRaw(frame);
            target.Append(route, target.Frames.Size, start);
        }
        pendingBytes += frame.Length;
    }

    public void Flush(Action<byte[]> send, RecordCapacity? capacity = null)
    {
        if (readyOutboxes.Count == 0)
            return;
        var group = selected.Count != 0 ? selected : readyOutboxes;
        byte[] batch;
        if (
            planned == null
            && capacity == null
            && group.Count == 1
            && planner.CanWriteDirectly(group[0])
        )
            batch = encoding.EncodeInPlace(group[0], ref pendingBytes);
        else
        {
            // Keep the encoded bytes and slice boundaries stable while later writes extend runs.
            if (planned == null)
            {
                planner.Plan(group);
                encoding.Encode(group, planner.Slices);
                planned = group;
            }
            if (capacity is RecordCapacity limit && BatchSender.RequiresWait(encoding.Size, limit))
                return;
            batch = encoding.Commit(planned, planner.Slices, ref pendingBytes);
            planned = null;
        }
        preferOrdered = selected.Count != 0;
        selected.Clear();
        // A driver can disconnect and clear all outboxes before returning.
        readyOutboxes.RemoveAll(outbox =>
        {
            outbox.IsReady = !outbox.IsEmpty;
            return !outbox.IsReady;
        });
        send(batch);
    }

    public void Clear()
    {
        isEncoding = false;
        currentOutbox = null;
        outboxes.Clear();
        readyOutboxes.Clear();
        selected.Clear();
        planned = null;
        planner.Slices.Clear();
        pendingBytes = 0;
        Aliases.Clear();
    }
}
