using System.Buffers.Binary;

namespace Typeport.Typedef.Core.Tests.Support;

internal static class PatternSetup
{
    internal static string CreateAbPatternBase64()
    {
        var classes = new byte[256];
        classes[(byte)'a'] = 1;
        classes[(byte)'b'] = 2;

        uint[] bases = [0, 4, 8, 12];
        // After "a", the slot for a second "a" leads to acceptance but belongs to another state.
        ushort[] next = [3, 1, 3, 3, 3, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3];
        ushort[] owner = [9, 0, 0, 9, 1, 9, 1, 9, 9, 9, 9, 9, 3, 3, 3, 3];
        byte[] acceptance = [0, 0, 1, 0];

        return CreateBase64(0, classes, bases, next, owner, acceptance);
    }

    internal static string CreateSingleStatePatternBase64(byte acceptance)
    {
        uint[] bases = [0];
        byte[] states = [acceptance];

        return CreateBase64(0, new byte[256], bases, [], [], states);
    }

    private static string CreateBase64(
        ushort start,
        byte[] classes,
        uint[] bases,
        ushort[] next,
        ushort[] owner,
        byte[] acceptance
    )
    {
        var bytes = new byte[266 + (5 * bases.Length) + (4 * next.Length)];
        BinaryPrimitives.WriteUInt16LittleEndian(bytes.AsSpan(0, 2), start);
        BinaryPrimitives.WriteUInt32LittleEndian(bytes.AsSpan(2, 4), (uint)bases.Length);
        BinaryPrimitives.WriteUInt32LittleEndian(bytes.AsSpan(6, 4), (uint)next.Length);
        Array.Copy(classes, 0, bytes, 10, classes.Length);

        var offset = 266;
        foreach (var item in bases)
        {
            BinaryPrimitives.WriteUInt32LittleEndian(bytes.AsSpan(offset, 4), item);
            offset += 4;
        }
        foreach (var item in next)
        {
            BinaryPrimitives.WriteUInt16LittleEndian(bytes.AsSpan(offset, 2), item);
            offset += 2;
        }
        foreach (var item in owner)
        {
            BinaryPrimitives.WriteUInt16LittleEndian(bytes.AsSpan(offset, 2), item);
            offset += 2;
        }
        Array.Copy(acceptance, 0, bytes, offset, acceptance.Length);

        return Convert.ToBase64String(bytes);
    }
}
