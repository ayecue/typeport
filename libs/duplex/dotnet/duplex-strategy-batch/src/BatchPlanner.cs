#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Strategy.Batch;

public sealed class BatchPlanner<TRoute> : IOrderedPlanner<TRoute>
{
    public int TargetBytes => FlushBytes;
    private int sharePerOutbox;
    private int pieceSize;
    private int outboxIndex;
    private int remainingShare;
    private bool hasFrames;

    public List<PlannedSlice<TRoute>> Slices { get; } = new List<PlannedSlice<TRoute>>();

    public const int FlushBytes = 64 * 1024;

    public bool CanWriteDirectly(IOrderedFrames<TRoute> outbox) =>
        outbox.Runs.Count - outbox.FirstRunIndex == 1
        && outbox.FrontRun!.End - outbox.UnsentStart <= FlushBytes
        && outbox.NextPieceStart == null;

    public void Plan(IReadOnlyList<IOrderedFrames<TRoute>> ready)
    {
        Slices.Clear();
        sharePerOutbox = FlushBytes / ready.Count;
        pieceSize = Math.Max(sharePerOutbox, FragmentRange.MinBytes);
        for (outboxIndex = 0; outboxIndex < ready.Count; outboxIndex++)
        {
            PlanOutbox(ready[outboxIndex]);
        }
    }

    private void PlanOutbox(IOrderedFrames<TRoute> outbox)
    {
        var front = outbox.FrontRun;
        if (front == null)
        {
            return;
        }
        remainingShare = sharePerOutbox;
        hasFrames = false;
        if (outbox.NextPieceStart != null)
        {
            PlanNextPiece(outbox, front, outbox.UnsentStart, outbox.NextPieceStart.Value);
            return;
        }
        var start = outbox.UnsentStart;
        for (var index = outbox.FirstRunIndex; index < outbox.Runs.Count; index++)
        {
            var run = outbox.Runs[index];
            if (!PlanRun(outbox, run, start))
            {
                return;
            }
            start = run.End;
        }
    }

    private bool PlanRun(IOrderedFrames<TRoute> outbox, FrameRun<TRoute> run, int start)
    {
        if (run.End - start <= remainingShare)
        {
            remainingShare -= run.End - start;
            AddFrames(run, start, run.End, run.LastFrameStart);
            return remainingShare > 0;
        }
        var end = start;
        var lastFrameStart = -1;
        while (end < run.End)
        {
            var frameEnd = outbox.GetFrameEnd(end);
            if (frameEnd < 0 || frameEnd > run.End)
            {
                return false;
            }
            var frameSize = frameEnd - end;
            if (frameSize <= remainingShare)
            {
                remainingShare -= frameSize;
                lastFrameStart = end;
                end = frameEnd;
                continue;
            }
            var isFirst = !hasFrames && lastFrameStart < 0;
            if (frameSize > pieceSize && (isFirst || remainingShare >= FragmentRange.MinBytes))
            {
                if (lastFrameStart >= 0)
                {
                    AddFrames(run, start, end, lastFrameStart);
                }
                AddPiece(
                    run,
                    FragmentRange.Create(end, isFirst ? pieceSize : remainingShare, frameEnd)
                );
                return false;
            }
            if (isFirst && frameSize <= pieceSize)
            {
                remainingShare = 0;
                lastFrameStart = end;
                end = frameEnd;
            }
            break;
        }
        if (lastFrameStart >= 0)
        {
            AddFrames(run, start, end, lastFrameStart);
        }
        return end == run.End && remainingShare > 0;
    }

    private void PlanNextPiece(
        IOrderedFrames<TRoute> outbox,
        FrameRun<TRoute> run,
        int frameStart,
        int pieceStart
    )
    {
        var frameEnd = outbox.GetFrameEnd(frameStart);
        if (frameEnd < 0 || frameEnd > run.End)
        {
            return;
        }
        AddPiece(run, FragmentRange.Create(pieceStart, pieceSize, frameEnd));
    }

    private void AddFrames(FrameRun<TRoute> run, int start, int end, int last)
    {
        Slices.Add(
            new PlannedSlice<TRoute>(outboxIndex, run.Route, start, end, last, FragmentPiece.None)
        );
        hasFrames = true;
    }

    private void AddPiece(FrameRun<TRoute> run, FragmentRange range)
    {
        Slices.Add(
            new PlannedSlice<TRoute>(
                outboxIndex,
                run.Route,
                range.Start,
                range.End,
                range.Start,
                range.Piece
            )
        );
    }
}
