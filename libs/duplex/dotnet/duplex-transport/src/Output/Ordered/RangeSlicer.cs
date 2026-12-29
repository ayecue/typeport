#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

/// <summary>
/// Translates strategy-issued <see cref="OutboxGrant"/>s into validated wire slices against
/// transport-owned <see cref="Outbox"/> storage. Enforces bounds, deduplication, positive budgets,
/// and fragment continuity independently of the strategy.
/// </summary>
internal static class RangeSlicer
{
    public static void Slice(
        IReadOnlyList<Outbox> group,
        IReadOnlyList<OutboxGrant> grants,
        List<PlannedSlice<SliceRoute>> slices,
        HashSet<int> seenOutboxes
    )
    {
        seenOutboxes.Clear();
        for (var i = 0; i < grants.Count; i++)
        {
            var grant = grants[i];
            if (grant.Outbox < 0 || grant.Outbox >= group.Count)
                continue;
            if (!seenOutboxes.Add(grant.Outbox))
                continue;
            SliceOutbox(group[grant.Outbox], grant, slices);
        }
    }

    private static void SliceOutbox(
        Outbox outbox,
        OutboxGrant grant,
        List<PlannedSlice<SliceRoute>> slices
    )
    {
        var front = outbox.FrontRun;
        if (front == null)
            return;

        var remainingShare = Math.Max(1, grant.ByteBudget);
        var pieceSize = Math.Max(1, grant.FragmentSize);
        var minFragment = Math.Max(1, Math.Min(grant.MinFragment, pieceSize));
        int? remainingFrames = grant.MaxFrames.HasValue ? Math.Max(1, grant.MaxFrames.Value) : null;

        if (outbox.NextPieceStart is int pieceStart)
        {
            SliceNextPiece(
                outbox,
                grant.Outbox,
                front,
                outbox.UnsentStart,
                pieceStart,
                pieceSize,
                slices
            );
            return;
        }

        var hasFrames = false;
        var start = outbox.UnsentStart;
        for (var index = outbox.FirstRunIndex; index < outbox.Runs.Count; index++)
        {
            var run = outbox.Runs[index];
            if (
                !SliceRun(
                    outbox,
                    grant.Outbox,
                    run,
                    start,
                    pieceSize,
                    minFragment,
                    ref remainingShare,
                    ref remainingFrames,
                    ref hasFrames,
                    slices
                )
            )
            {
                return;
            }
            start = run.End;
        }
    }

    private static bool SliceRun(
        Outbox outbox,
        int outboxIndex,
        FrameRun<SliceRoute> run,
        int start,
        int pieceSize,
        int minFragment,
        ref int remainingShare,
        ref int? remainingFrames,
        ref bool hasFrames,
        List<PlannedSlice<SliceRoute>> slices
    )
    {
        if (remainingFrames == null && run.End - start <= remainingShare)
        {
            remainingShare -= run.End - start;
            AddFrames(outboxIndex, run, start, run.End, run.LastFrameStart, ref hasFrames, slices);
            return remainingShare > 0;
        }

        var end = start;
        var lastFrameStart = -1;
        while (end < run.End)
        {
            if (remainingFrames is int limit && limit <= 0)
                break;

            var frameEnd = outbox.GetFrameEnd(end);
            if (frameEnd < 0 || frameEnd > run.End)
                return false;

            var frameSize = frameEnd - end;
            if (frameSize <= remainingShare)
            {
                remainingShare -= frameSize;
                lastFrameStart = end;
                end = frameEnd;
                if (remainingFrames.HasValue)
                    remainingFrames = remainingFrames.Value - 1;
                continue;
            }

            var isFirst = !hasFrames && lastFrameStart < 0;
            if (frameSize > pieceSize && (isFirst || remainingShare >= minFragment))
            {
                if (lastFrameStart >= 0)
                    AddFrames(outboxIndex, run, start, end, lastFrameStart, ref hasFrames, slices);
                AddPiece(
                    outboxIndex,
                    run,
                    end,
                    isFirst ? pieceSize : remainingShare,
                    frameEnd,
                    slices
                );
                return false;
            }

            if (isFirst && frameSize <= pieceSize)
            {
                remainingShare = 0;
                lastFrameStart = end;
                end = frameEnd;
                if (remainingFrames.HasValue)
                    remainingFrames = remainingFrames.Value - 1;
            }
            break;
        }

        if (lastFrameStart >= 0)
            AddFrames(outboxIndex, run, start, end, lastFrameStart, ref hasFrames, slices);

        return end == run.End
            && remainingShare > 0
            && (remainingFrames == null || remainingFrames.Value > 0);
    }

    private static void SliceNextPiece(
        Outbox outbox,
        int outboxIndex,
        FrameRun<SliceRoute> run,
        int frameStart,
        int pieceStart,
        int pieceSize,
        List<PlannedSlice<SliceRoute>> slices
    )
    {
        var frameEnd = outbox.GetFrameEnd(frameStart);
        if (frameEnd < 0 || frameEnd > run.End)
            return;
        AddPiece(outboxIndex, run, pieceStart, pieceSize, frameEnd, slices);
    }

    private static void AddFrames(
        int outboxIndex,
        FrameRun<SliceRoute> run,
        int start,
        int end,
        int lastFrameStart,
        ref bool hasFrames,
        List<PlannedSlice<SliceRoute>> slices
    )
    {
        slices.Add(
            new PlannedSlice<SliceRoute>(
                outboxIndex,
                run.Route,
                start,
                end,
                lastFrameStart,
                FragmentPiece.None
            )
        );
        hasFrames = true;
    }

    private static void AddPiece(
        int outboxIndex,
        FrameRun<SliceRoute> run,
        int start,
        int size,
        int frameEnd,
        List<PlannedSlice<SliceRoute>> slices
    )
    {
        var end = Math.Min(start + size, frameEnd);
        var piece = end == frameEnd ? FragmentPiece.LastPiece : FragmentPiece.Continuation;
        slices.Add(new PlannedSlice<SliceRoute>(outboxIndex, run.Route, start, end, start, piece));
    }
}
