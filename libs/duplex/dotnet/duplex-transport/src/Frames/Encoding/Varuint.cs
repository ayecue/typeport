#nullable enable
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Frames;

internal static class Varuint
{
    public static int GetLength(uint value)
    {
        var length = 1;
        while ((value >>= 7) != 0)
            length++;
        return length;
    }

    public static int FindEnd(byte[] bytes, int offset)
    {
        for (var index = offset; index < bytes.Length && index - offset < 10; index++)
        {
            if ((bytes[index] & 0x80) == 0)
            {
                return index + 1;
            }
        }
        return -1;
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
