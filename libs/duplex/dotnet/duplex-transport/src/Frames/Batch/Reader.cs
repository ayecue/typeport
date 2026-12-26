#nullable enable
using Typeport.Typecast.Binary.Errors;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Frames;

internal sealed class BatchReader
{
    private readonly BinaryReader reader;
    private uint remainingSlices;

    private BatchReader(byte[] bytes)
    {
        reader = new BinaryReader(bytes);
        Core = reader.ReadU8();
        remainingSlices = reader.ReadU32();
        if (remainingSlices == 0)
        {
            throw new DecodeException("a batch without slices");
        }
    }

    public byte Core { get; }

    public static BatchReader? CreateFromBytes(byte[] bytes)
    {
        try
        {
            return new BatchReader(bytes);
        }
        catch (DecodeException)
        {
            return null;
        }
    }

    public Slice? ReadNext()
    {
        if (remainingSlices == 0)
        {
            return null;
        }
        remainingSlices--;
        var key = SliceKey.Read(reader);
        var length = remainingSlices == 0 ? reader.UnreadLength : reader.ReadLength();
        var start = reader.Offset;
        reader.Skip(length);
        return new Slice(key, start, start + length);
    }
}
