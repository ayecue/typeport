#nullable enable
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Frames;

internal static class Varuint
{
    public static int GetLength(uint value)
    {
        if (value < 128u)
            return 1;
        if (value < 16_384u)
            return 2;
        if (value < 2_097_152u)
            return 3;
        if (value < 268_435_456u)
            return 4;
        return 5;
    }

    public static int FindEnd(byte[] bytes, int offset)
    {
        if (offset < 0 || offset >= bytes.Length)
        {
            return -1;
        }

        byte first = bytes[offset];
        int tail = 0;
        byte probe = first;
        while ((probe & 0x80) != 0)
        {
            tail++;
            probe <<= 1;
        }

        int end = offset + 1 + tail;
        return end <= bytes.Length ? end : -1;
    }

    public static int FindFrameEnd(byte[] bytes, int offset, int limit)
    {
        var lengthEnd = FindEnd(bytes, offset + 1);
        if (lengthEnd < 0 || lengthEnd > limit)
        {
            return -1;
        }
        var reader = new BinaryReader(bytes, offset + 1, lengthEnd);
        return lengthEnd + reader.ReadLength();
    }
}
