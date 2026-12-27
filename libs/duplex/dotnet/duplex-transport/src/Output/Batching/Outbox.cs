#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Network;

internal sealed class Outbox : IOrderedFrames<SliceRoute>
{
    public Outbox()
    {
        Encoder = new FrameEncoder(Frames);
    }

    public BinaryWriter Frames { get; } = new BinaryWriter();

    public FrameEncoder Encoder { get; }

    public List<FrameRun<SliceRoute>> Runs { get; } = new List<FrameRun<SliceRoute>>();

    public int FirstRunIndex { get; private set; }

    public int UnsentStart { get; private set; }

    // A selected prefix must finish first, but sending it cannot advance an ordered boundary.
    private int deliveryBytes;
    public long OrderedOffset { get; private set; }
    public int OrderedBytes => Frames.Size - UnsentStart - deliveryBytes;
    public bool IsDeliveryBlocked => NextPieceStart != null || deliveryBytes != 0;

    public int? NextPieceStart { get; private set; }

    public bool IsReady { get; set; }

    public bool IsEmpty => FirstRunIndex == Runs.Count;

    public FrameRun<SliceRoute>? FrontRun =>
        FirstRunIndex < Runs.Count ? Runs[FirstRunIndex] : null;

    public void Append(SliceRoute route, int end, int last)
    {
        var run = Runs.Count > FirstRunIndex ? Runs[Runs.Count - 1] : null;
        if (run != null && run.Route.Equals(route))
        {
            run.End = end;
            run.LastFrameStart = last;
            return;
        }
        Runs.Add(new FrameRun<SliceRoute>(route, end, last));
    }

    public int GetFrameEnd(int start) => Varuint.FindFrameEnd(Frames.Buffer, start, Frames.Size);

    public void RecordSentPiece(int end, bool isLastPiece)
    {
        if (!isLastPiece)
        {
            NextPieceStart = end;
            return;
        }
        NextPieceStart = null;
        AdvanceSendPosition(end);
    }

    public void AdvanceSendPosition(int end)
    {
        var length = end - UnsentStart;
        var delivery = Math.Min(length, deliveryBytes);
        deliveryBytes -= delivery;
        OrderedOffset = unchecked(OrderedOffset + (length - delivery));
        UnsentStart = end;
        while (FirstRunIndex < Runs.Count && Runs[FirstRunIndex].End <= end)
        {
            FirstRunIndex++;
        }
    }

    public void AppendDelivery(SliceRoute route, byte[] frame, bool first)
    {
        if (first && !IsEmpty)
        {
            Prepend(route, frame);
            deliveryBytes = frame.Length;
            return;
        }
        var start = Frames.Size;
        Frames.WriteRaw(frame);
        Append(route, Frames.Size, start);
        deliveryBytes = Frames.Size - UnsentStart;
    }

    private void Prepend(SliceRoute route, byte[] frame)
    {
        var end = Frames.Size;
        Frames.WriteRaw(frame);
        Buffer.BlockCopy(
            Frames.Buffer,
            UnsentStart,
            Frames.Buffer,
            UnsentStart + frame.Length,
            end - UnsentStart
        );
        Buffer.BlockCopy(frame, 0, Frames.Buffer, UnsentStart, frame.Length);
        for (var i = FirstRunIndex; i < Runs.Count; i++)
        {
            Runs[i].End += frame.Length;
            Runs[i].LastFrameStart += frame.Length;
        }
        Runs.Insert(
            FirstRunIndex,
            new FrameRun<SliceRoute>(route, UnsentStart + frame.Length, UnsentStart)
        );
    }

    public void TrimFramePrefix()
    {
        if (FirstRunIndex == Runs.Count)
        {
            Runs.Clear();
            FirstRunIndex = 0;
            UnsentStart = 0;
            NextPieceStart = null;
            Frames.Reset();
            return;
        }
        if (UnsentStart < 64 * 1024 || UnsentStart * 2 < Frames.Size)
        {
            return;
        }
        var shift = UnsentStart;
        var size = Frames.Size;
        System.Buffer.BlockCopy(Frames.Buffer, shift, Frames.Buffer, 0, size - shift);
        Frames.Truncate(size - shift);
        Runs.RemoveRange(0, FirstRunIndex);
        FirstRunIndex = 0;
        foreach (var run in Runs)
        {
            run.End -= shift;
            run.LastFrameStart -= shift;
        }
        if (NextPieceStart != null)
        {
            NextPieceStart -= shift;
        }
        UnsentStart = 0;
    }
}
