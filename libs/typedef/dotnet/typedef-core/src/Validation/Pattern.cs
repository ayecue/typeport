#nullable enable
using System;
using System.Buffers.Binary;

namespace Typeport.Typedef.Core.Validation;

public sealed class Pattern
{
    private const int StateCountOffset = 2;
    private const int SlotCountOffset = 6;
    private const int ClassTableOffset = 10;
    private const int ClassTableLength = 256;

    private readonly byte[] byteClasses;
    private readonly ushort start;
    private readonly uint[] bases;
    private readonly ushort[] next;
    private readonly ushort[] owner;
    private readonly byte[] acceptance;

    private Pattern(
        byte[] byteClasses,
        ushort start,
        uint[] bases,
        ushort[] next,
        ushort[] owner,
        byte[] acceptance
    )
    {
        this.byteClasses = byteClasses;
        this.start = start;
        this.bases = bases;
        this.next = next;
        this.owner = owner;
        this.acceptance = acceptance;
    }

    public static Pattern Decode(string base64)
    {
        var bytes = Convert.FromBase64String(base64);
        var start = BinaryPrimitives.ReadUInt16LittleEndian(bytes.AsSpan(0));
        var states = (int)BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(StateCountOffset));
        var slots = (int)BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(SlotCountOffset));
        var classes = new byte[ClassTableLength];
        Array.Copy(bytes, ClassTableOffset, classes, 0, ClassTableLength);
        var offset = ClassTableOffset + ClassTableLength;
        var bases = new uint[states];
        for (var index = 0; index < states; index++, offset += 4)
        {
            bases[index] = BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(offset));
        }
        var next = new ushort[slots];
        for (var index = 0; index < slots; index++, offset += 2)
        {
            next[index] = BinaryPrimitives.ReadUInt16LittleEndian(bytes.AsSpan(offset));
        }
        var owner = new ushort[slots];
        for (var index = 0; index < slots; index++, offset += 2)
        {
            owner[index] = BinaryPrimitives.ReadUInt16LittleEndian(bytes.AsSpan(offset));
        }
        var acceptance = new byte[states];
        Array.Copy(bytes, offset, acceptance, 0, states);
        return new Pattern(classes, start, bases, next, owner, acceptance);
    }

    public bool Matches(byte[] bytes, int from, int to)
    {
        var state = start;
        for (var index = from; index < to; index++)
        {
            var slot = bases[state] + byteClasses[bytes[index]];
            if (slot >= owner.Length || owner[slot] != state)
            {
                return false;
            }
            state = next[slot];
        }
        return acceptance[state] == 1;
    }
}
