#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Network;

internal sealed class Outbox
{
    /// <summary>
    /// Temporary staging buffer that collects consecutive stream item payloads ([len][body]...)
    /// for one (route, itemKind, id) and writes one complete frame into Outbox.Frames when a
    /// different frame arrives, the pack fills, or the outbox flushes.
    /// </summary>
    private sealed class StreamBuffer
    {
        private readonly BinaryWriter bytes = new BinaryWriter();
        private SliceRoute route;
        private byte itemKind;
        private uint id;
        private ushort count;
        private int firstBodyOffset;

        public bool IsEmpty => count == 0;

        public int Size => bytes.Size;

        public bool CanAppend(
            SliceRoute candidateRoute,
            byte candidateKind,
            uint candidateId,
            int bodyLength,
            int packCap
        )
        {
            if (count == 0)
                return true;
            if (
                itemKind != candidateKind
                || id != candidateId
                || !route.Equals(candidateRoute)
                || count == ushort.MaxValue
            )
                return false;

            var itemBytes = Varuint.GetLength((uint)bodyLength) + bodyLength;
            return StreamPack.GetPackedFrameLength(id, bytes.Size + itemBytes) <= packCap;
        }

        public int Append(
            SliceRoute itemRoute,
            byte kind,
            uint exchangeId,
            byte[] body,
            int bodyLength
        )
        {
            var before = bytes.Size;
            if (count == 0)
            {
                route = itemRoute;
                itemKind = kind;
                id = exchangeId;
                bytes.WriteLength(bodyLength);
                firstBodyOffset = bytes.Size;
            }
            else if (bodyLength < 128)
                bytes.WriteByte((byte)bodyLength);
            else
                bytes.WriteLength(bodyLength);

            bytes.WriteRaw(body, 0, bodyLength);
            count++;
            return bytes.Size - before;
        }

        public bool TryWriteFrameTo(
            BinaryWriter writer,
            out SliceRoute flushedRoute,
            out int frameStart,
            out int delta
        )
        {
            if (count == 0)
            {
                flushedRoute = default;
                frameStart = 0;
                delta = 0;
                return false;
            }

            frameStart = writer.Size;
            var oldStaged = bytes.Size;
            if (count == 1)
            {
                var bodyLength = oldStaged - firstBodyOffset;
                var payloadLength = Varuint.GetLength(id) + bodyLength;
                writer.WriteByte(itemKind);
                writer.WriteLength(payloadLength);
                writer.WriteU32(id);
                writer.WriteRaw(bytes.Buffer, firstBodyOffset, oldStaged);
            }
            else
            {
                var payloadLength = Varuint.GetLength(id) + 2 + oldStaged;
                writer.WriteByte(StreamPack.GetPackedKind(itemKind));
                writer.WriteLength(payloadLength);
                writer.WriteU32(id);
                writer.WriteByte((byte)(count & 0xff));
                writer.WriteByte((byte)(count >> 8));
                writer.WriteRaw(bytes.Buffer, 0, oldStaged);
            }

            flushedRoute = route;
            delta = (writer.Size - frameStart) - oldStaged;
            bytes.Reset();
            count = 0;
            return true;
        }
    }

    private readonly StreamBuffer stream = new StreamBuffer();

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
    public int OrderedBytes => Frames.Size - UnsentStart - deliveryBytes + stream.Size;
    public int PendingBytes => Frames.Size - UnsentStart + stream.Size;
    public bool IsDeliveryBlocked => NextPieceStart != null || deliveryBytes != 0;

    public int? NextPieceStart { get; private set; }

    public bool IsReady { get; set; }

    public bool HasStagedStream => !stream.IsEmpty;

    public bool IsEmpty => FirstRunIndex == Runs.Count && stream.IsEmpty;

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

    public int AppendStreamItem(
        SliceRoute route,
        long maxFrame,
        byte itemKind,
        uint id,
        byte[] body,
        int bodyLength
    )
    {
        var packCap = (int)Math.Min(maxFrame, FrameLayout.MaxPackedFrameBytes);
        var delta = 0;
        if (!stream.CanAppend(route, itemKind, id, bodyLength, packCap))
            delta += FlushStream();
        return delta + stream.Append(route, itemKind, id, body, bodyLength);
    }

    public int FlushStream()
    {
        if (!stream.TryWriteFrameTo(Frames, out var route, out var start, out var delta))
            return 0;
        Append(route, Frames.Size, start);
        return delta;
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
