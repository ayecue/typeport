using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Tests;

internal static class PayloadReader
{
    public static List<byte[]> Read(List<byte[]> batches)
    {
        var payloads = new List<byte[]>();
        var fragments = new List<byte[]>();

        foreach (var batch in batches)
        {
            var reader = BatchReader.CreateFromBytes(batch)!;
            for (var slice = reader.ReadNext(); slice != null; slice = reader.ReadNext())
            {
                ReadSlice(batch, slice.Value, payloads, fragments);
            }
        }
        return payloads;
    }

    private static void ReadSlice(
        byte[] batch,
        Slice slice,
        List<byte[]> payloads,
        List<byte[]> fragments
    )
    {
        var reader = new BinaryReader(batch, slice.Start, slice.End);

        while (reader.UnreadLength > 0)
        {
            var kind = reader.ReadByte();
            var length =
                (kind & FrameLayout.LastFrame) == 0 ? reader.ReadLength() : reader.UnreadLength;
            var end = reader.Offset + length;
            var frameKind = (FrameKind)(kind & FrameLayout.KindMask);

            if (frameKind != FrameKind.Fragment)
            {
                payloads.Add(ReadBody(reader, frameKind, end));
                continue;
            }

            var ends = reader.ReadBool();
            fragments.Add(reader.GetRemainder().TakeAll());
            reader.Skip(reader.UnreadLength);
            if (!ends)
            {
                continue;
            }

            var frame = fragments.SelectMany(bytes => bytes).ToArray();
            var fragmentReader = new BinaryReader(frame);
            var fragmentKind = (FrameKind)(fragmentReader.ReadByte() & FrameLayout.KindMask);
            var frameLength = fragmentReader.ReadLength();
            payloads.Add(
                ReadBody(fragmentReader, fragmentKind, fragmentReader.Offset + frameLength)
            );
            fragments.Clear();
        }
    }

    private static byte[] ReadBody(BinaryReader reader, FrameKind kind, int end)
    {
        if (kind == FrameKind.Message)
        {
            reader.ReadU32();
        }
        var sliceEnd = reader.End;
        reader.End = end;
        var body = reader.GetRemainder().TakeAll();
        reader.End = sliceEnd;
        reader.Offset = end;
        return body;
    }
}
