#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.Strategy.Batch;

namespace Typeport.Duplex.Internal.Network;

internal sealed class Egress
{
    private sealed class OutboxQueueView : IOrderedQueues
    {
        private IReadOnlyList<Outbox> group = Array.Empty<Outbox>();

        public void Bind(IReadOnlyList<Outbox> group) => this.group = group;

        public int Count => group.Count;

        public bool HasRuns(int outbox) =>
            outbox >= 0 && outbox < group.Count && group[outbox].FrontRun != null;

        public int GetPendingBytes(int outbox) =>
            outbox >= 0 && outbox < group.Count ? group[outbox].PendingBytes : 0;

        public bool IsFragmenting(int outbox) =>
            outbox >= 0 && outbox < group.Count && group[outbox].NextPieceStart != null;
    }

    internal int PendingBytes => pendingBytes;
    private bool preferOrdered;

    private readonly Dictionary<ulong, Outbox> outboxes = new Dictionary<ulong, Outbox>();
    private readonly List<Outbox> readyOutboxes = new List<Outbox>();
    private readonly List<Outbox> selectedOutboxes = new(1);
    private readonly List<int> readyIndices = new();
    private readonly List<OutboxGrant> grants = new();
    private readonly List<PlannedSlice<SliceRoute>> slices = new();
    private readonly HashSet<int> seenOutboxes = new();
    private readonly OutboxQueueView queueView = new();
    private List<Outbox>? next;
    private readonly BatchEncoding encoding;
    private readonly IOrderedStrategy strategy;
    private readonly bool isDefaultBatch;
    private int pendingBytes;
    private Outbox? currentOutbox;
    private SliceRoute currentRoute;
    private bool isEncoding;
    private bool hasStagedStream;
    private int frameStart;
    private long maxFrameLength = long.MaxValue;

    public OutboundAliasTable Aliases { get; } = new OutboundAliasTable();

    public Egress(IOrderedStrategy? strategy = null)
    {
        this.strategy = strategy ?? new BatchStrategy();
        isDefaultBatch = this.strategy is BatchStrategy;
        encoding = new BatchEncoding(Aliases);
    }

    public bool IsFull => pendingBytes >= Math.Max(1, strategy.GetFlushThreshold(pendingBytes));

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
        var outbox = currentOutbox;
        isEncoding = true;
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

    public bool CommitStreamItem(byte itemKind, uint id, byte[] body, int length)
    {
        if (!isEncoding)
            return false;
        isEncoding = false;
        if (StreamPack.GetSingleFrameLength(id, length) > maxFrameLength)
            throw ChannelException.CreateRejection(ErrorCode.Overload);
        var outbox = currentOutbox!;
        var delta = outbox.AppendStreamItem(
            currentRoute,
            maxFrameLength,
            itemKind,
            id,
            body,
            length
        );
        MarkReady(outbox);
        pendingBytes += delta;
        if (outbox.HasStagedStream)
            hasStagedStream = true;
        return true;
    }

    public bool CommitFrame(FrameEncoder scratch)
    {
        if (!isEncoding)
            return false;
        var outbox = currentOutbox!;
        if (hasStagedStream)
            FlushStream(outbox);
        frameStart = outbox.Frames.Size;
        try
        {
            scratch.CopyTo(outbox.Encoder);
        }
        catch
        {
            CancelFrame();
            throw;
        }
        return CommitFrame();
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
        if (hasStagedStream && outbox.HasStagedStream)
        {
            var end = frames.Size;
            FlushStream(outbox);
            var streamLength = frames.Size - end;
            if (streamLength > 0)
            {
                var temp = new byte[streamLength];
                Buffer.BlockCopy(frames.Buffer, end, temp, 0, streamLength);
                Buffer.BlockCopy(
                    frames.Buffer,
                    start,
                    frames.Buffer,
                    start + streamLength,
                    frameLength
                );
                Buffer.BlockCopy(temp, 0, frames.Buffer, start, streamLength);
                var streamRun = outbox.Runs[outbox.Runs.Count - 1];
                streamRun.End = start + streamLength;
                streamRun.LastFrameStart = start;
                outbox.Append(currentRoute, frames.Size, last.Value + streamLength);
                pendingBytes += frameLength;
                return true;
            }
        }
        outbox.Append(currentRoute, frames.Size, last.Value);
        pendingBytes += frameLength;
        return true;
    }

    private void FlushStream(Outbox outbox)
    {
        var delta = outbox.FlushStream();
        if (delta != 0)
            pendingBytes += delta;
    }

    private void FlushReadyStreams()
    {
        if (!hasStagedStream)
            return;
        for (var i = 0; i < readyOutboxes.Count; i++)
            FlushStream(readyOutboxes[i]);
        hasStagedStream = false;
    }

    private void MarkReady(Outbox outbox)
    {
        if (outbox.IsReady)
            return;
        outbox.IsReady = true;
        readyOutboxes.Add(outbox);
    }

    public bool HasDeferredRecord => next != null;

    public void SelectDelivery(DeliveryRegistry delivery)
    {
        if (
            next != null
            || selectedOutboxes.Count != 0
            || !delivery.IsReady
            || (preferOrdered && !IsEmpty)
        )
            return;
        FlushReadyStreams();
        try
        {
            delivery.Select(
                Math.Max(1, strategy.TargetBytes),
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
            selectedOutboxes.Clear();
            preferOrdered = true;
            throw;
        }
    }

    private void AppendDelivery(SliceRoute route, byte[] frame)
    {
        var target = GetOutbox(route.PeerKey);
        if (hasStagedStream)
            FlushStream(target);
        var first = selectedOutboxes.Count == 0;
        if (first)
        {
            selectedOutboxes.Add(target);
            MarkReady(target);
        }
        target.AppendDelivery(route, frame, first);
        pendingBytes += frame.Length;
    }

    private bool CanWriteDirectly(Outbox outbox) =>
        outbox.Runs.Count - outbox.FirstRunIndex == 1
        && outbox.FrontRun!.End - outbox.UnsentStart <= Math.Max(1, strategy.TargetBytes)
        && outbox.NextPieceStart == null;

    private void PlanGroup(List<Outbox> group)
    {
        readyIndices.Clear();
        for (var i = 0; i < group.Count; i++)
            readyIndices.Add(i);

        queueView.Bind(group);
        strategy.Begin(readyIndices, queueView);
        grants.Clear();
        slices.Clear();

        if (strategy.Plan(queueView, grants))
            RangeSlicer.Slice(group, grants, slices, seenOutboxes);

        // Stall prevention: if a custom strategy produced no valid slices while runs exist,
        // emit one frame/fragment from the first ready outbox so progress is always guaranteed.
        if (slices.Count == 0)
        {
            for (var i = 0; i < group.Count; i++)
            {
                if (group[i].FrontRun == null)
                    continue;
                grants.Clear();
                grants.Add(OutboxGrant.SingleFrame(i, Math.Max(1, strategy.TargetBytes)));
                RangeSlicer.Slice(group, grants, slices, seenOutboxes);
                break;
            }
        }
    }

    public void Flush(Action<byte[]> send, RecordCapacity? capacity = null)
    {
        if (readyOutboxes.Count == 0)
            return;
        FlushReadyStreams();
        var group = selectedOutboxes.Count != 0 ? selectedOutboxes : readyOutboxes;
        byte[] batch;
        if (
            next == null
            && capacity == null
            && isDefaultBatch
            && group.Count == 1
            && CanWriteDirectly(group[0])
        )
        {
            batch = encoding.EncodeInPlace(group[0], ref pendingBytes);
        }
        else
        {
            // Retain the encoded bytes and slice boundaries unchanged while later writes extend runs.
            if (next == null)
            {
                PlanGroup(group);
                encoding.Encode(group, slices);
                next = group;
            }
            if (capacity is RecordCapacity limit && BatchSender.RequiresWait(encoding.Size, limit))
                return;
            var committedGroup = next;
            next = null;
            batch = encoding.Commit(committedGroup, slices, ref pendingBytes);
            queueView.Bind(committedGroup);
            strategy.Commit(queueView);
            strategy.Reset();
        }
        preferOrdered = selectedOutboxes.Count != 0;
        selectedOutboxes.Clear();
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
        hasStagedStream = false;
        currentOutbox = null;
        outboxes.Clear();
        readyOutboxes.Clear();
        selectedOutboxes.Clear();
        readyIndices.Clear();
        grants.Clear();
        slices.Clear();
        seenOutboxes.Clear();
        next = null;
        strategy.Reset();
        pendingBytes = 0;
        Aliases.Clear();
    }
}
