#nullable enable
using Typeport.Duplex.Integration;
using Typeport.Typecast.Binary.Errors;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Frames;

internal ref struct BatchWriter
{
    internal const byte CoreMajor = 1;

    private readonly BinaryWriter writer;
    private int remainingSlices;

    public BatchWriter(BinaryWriter writer, byte core, int slices)
    {
        writer.Reset();
        writer.WriteU8(core);
        writer.WriteU32((uint)slices);
        this.writer = writer;
        remainingSlices = slices;
    }

    public void WriteSlice(SliceKey key, byte[] bytes, int start, int end, int lastFrameStart)
    {
        remainingSlices--;
        key.Write(writer);
        var lastBodyStart = Varuint.FindEnd(bytes, lastFrameStart + 1);
        if (lastBodyStart < 0 || lastBodyStart > end)
        {
            throw new DecodeException("a truncated frame");
        }
        if (remainingSlices > 0)
        {
            writer.WriteLength(end - start - (lastBodyStart - lastFrameStart - 1));
        }
        writer.WriteRaw(bytes, start, lastFrameStart);
        writer.WriteByte((byte)(bytes[lastFrameStart] | FrameLayout.LastFrame));
        writer.WriteRaw(bytes, lastBodyStart, end);
    }

    public void WriteFragment(SliceKey key, byte[] bytes, int start, int end, bool isLastPiece)
    {
        remainingSlices--;
        key.Write(writer);
        if (remainingSlices > 0)
        {
            writer.WriteLength(2 + end - start);
        }
        writer.WriteByte((byte)((byte)FrameKind.Fragment | FrameLayout.LastFrame));
        writer.WriteByte(isLastPiece ? FrameLayout.LastPiece : (byte)0);
        writer.WriteRaw(bytes, start, end);
    }
}
