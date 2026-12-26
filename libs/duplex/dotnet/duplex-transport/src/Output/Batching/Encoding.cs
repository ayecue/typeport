#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Network;

internal sealed class BatchEncoding
{
    private readonly BinaryWriter batchWriter = new();
    private readonly OutboundAliasTable aliases;

    public BatchEncoding(OutboundAliasTable aliases) => this.aliases = aliases;

    public int Size => batchWriter.Size;

    public void Encode(List<Outbox> outboxes, List<PlannedSlice<SliceRoute>> slices)
    {
        var batch = new BatchWriter(batchWriter, BatchWriter.CoreMajor, slices.Count);
        foreach (var slice in slices)
        {
            var key = aliases.GetKey(slice.Route);
            var bytes = outboxes[slice.Outbox].Frames.Buffer;
            if (slice.Piece == FragmentPiece.None)
            {
                batch.WriteSlice(key, bytes, slice.Start, slice.End, slice.LastFrameStart);
            }
            else
            {
                batch.WriteFragment(
                    key,
                    bytes,
                    slice.Start,
                    slice.End,
                    slice.Piece == FragmentPiece.LastPiece
                );
            }
        }
    }

    public byte[] Commit(
        List<Outbox> outboxes,
        List<PlannedSlice<SliceRoute>> slices,
        ref int pendingBytes
    )
    {
        foreach (var slice in slices)
        {
            pendingBytes -= slice.End - slice.Start;
            if (slice.Piece == FragmentPiece.None)
            {
                outboxes[slice.Outbox].AdvanceSendPosition(slice.End);
            }
            else
            {
                outboxes[slice.Outbox]
                    .RecordSentPiece(slice.End, slice.Piece == FragmentPiece.LastPiece);
            }
        }
        foreach (var outbox in outboxes)
        {
            outbox.TrimFramePrefix();
        }
        slices.Clear();
        aliases.Reclaim();
        return batchWriter.ToArray();
    }

    public byte[] EncodeInPlace(Outbox outbox, ref int pendingBytes)
    {
        var run = outbox.FrontRun!;
        var start = outbox.UnsentStart;
        new BatchWriter(batchWriter, BatchWriter.CoreMajor, 1).WriteSlice(
            aliases.GetKey(run.Route),
            outbox.Frames.Buffer,
            start,
            run.End,
            run.LastFrameStart
        );
        pendingBytes -= run.End - start;
        outbox.AdvanceSendPosition(run.End);
        outbox.TrimFramePrefix();
        aliases.Reclaim();
        return batchWriter.ToArray();
    }
}
