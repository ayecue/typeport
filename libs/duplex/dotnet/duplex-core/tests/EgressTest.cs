using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Tests;

public class EgressTest
{
    [Fact]
    public void Should_compact_complete_frames_and_a_fragment()
    {
        var egress = new Egress();
        var payloads = new[]
        {
            Enumerable.Repeat((byte)1, 40_000).ToArray(),
            Enumerable.Repeat((byte)2, 40_000).ToArray(),
            Enumerable.Repeat((byte)3, 40_000).ToArray(),
            Enumerable.Repeat((byte)4, 120_000).ToArray(),
        };
        var route = new SliceRoute(Role.Client, 1, 0);

        foreach (var payload in payloads)
        {
            egress.Begin(route, 0, long.MaxValue, 0).WriteEncodedMessage(0, null, payload);
            Assert.True(egress.CommitFrame());
        }

        var batches = new List<byte[]>();
        for (var count = 0; !egress.IsEmpty && count < 10; count++)
        {
            egress.Flush(batches.Add);
        }

        Assert.True(egress.IsEmpty);
        Assert.Equal(payloads, ReadPayloads(batches));
    }

    private static List<byte[]> ReadPayloads(List<byte[]> batches)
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
        reader.End = end;
        var body = reader.GetRemainder().TakeAll();
        reader.Offset = end;
        return body;
    }
}
