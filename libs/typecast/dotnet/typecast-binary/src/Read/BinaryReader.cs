#nullable enable
using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Binary.Values;
using Typeport.Typecast.Core.Imports;
using Typeport.Typedef.Core.Validation;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Binary.Read;

public sealed class BinaryReader
{
    private const byte Continuation = 0x80;

    private static readonly ulong[] MinCanonical =
    {
        0,
        1UL << 7,
        1UL << 14,
        1UL << 21,
        1UL << 28,
        1UL << 35,
        1UL << 42,
        1UL << 49,
        1UL << 56,
    };

    private readonly byte[] buffer;
    private List<int>? path;

    public BinaryReader(byte[] buffer)
        : this(buffer, 0, buffer.Length) { }

    public BinaryReader(byte[] buffer, int start, int end)
    {
        this.buffer = buffer;
        Offset = start;
        End = end;
    }

    public ushort Minor { get; set; } = BinaryWriter.NewestMinor;

    public ushort EnterImportMinor(params ushort[] minors)
    {
        var importerMinor = Minor;
        Minor = new ImportMinorMapping(minors).Resolve(importerMinor);
        return importerMinor;
    }

    public bool Validates { get; set; }

    public int Offset { get; set; }

    public int End { get; set; }

    public byte[] Buffer => buffer;

    public int UnreadLength => End - Offset;

    public BinaryReader GetRemainder() => new BinaryReader(buffer, Offset, End) { Minor = Minor };

    public void EnsureUnread(int length)
    {
        if (length < 0 || length > End - Offset)
        {
            throw new DecodeException("unexpected end of input");
        }
    }

    public void VerifyEnd()
    {
        if (Offset != End)
        {
            throw new DecodeException("trailing input");
        }
    }

    public void Skip(int length)
    {
        if (length < 0 || length > End - Offset)
        {
            throw new DecodeException("unexpected end of input");
        }
        Offset += length;
    }

    public byte ReadByte()
    {
        if (Offset >= End)
        {
            throw new DecodeException("unexpected end of input");
        }
        return buffer[Offset++];
    }

    public byte ReadFlags(byte mask) => ReadFlagsChecked(mask, 0);

    public byte ReadFlagsChecked(byte mask, byte canonicalPairs)
    {
        var flags = ReadByte();
        if ((flags & ~mask) != 0 || (((flags >> 1) & ~flags & canonicalPairs) != 0))
        {
            throw new DecodeException("invalid flags");
        }
        return flags;
    }

    public bool ReadBool()
    {
        var value = ReadByte();
        if (value > 1)
        {
            throw new DecodeException("invalid boolean");
        }
        return value == 1;
    }

    public List<bool> ReadBoolList(int count)
    {
        var byteLen = (count + 7) >> 3;
        var start = Offset;
        Skip(byteLen);
        var rem = count & 7;
        if (rem != 0 && (buffer[start + byteLen - 1] >> rem) != 0)
        {
            throw new DecodeException("invalid boolean");
        }

        var items = new List<bool>(count);
        var full = count >> 3;
        for (var index = 0; index < full; index++)
        {
            var current = buffer[start + index];
            items.Add((current & 1) != 0);
            items.Add((current & 2) != 0);
            items.Add((current & 4) != 0);
            items.Add((current & 8) != 0);
            items.Add((current & 16) != 0);
            items.Add((current & 32) != 0);
            items.Add((current & 64) != 0);
            items.Add((current & 128) != 0);
        }
        if (rem != 0)
        {
            var last = buffer[start + full];
            for (var bit = 0; bit < rem; bit++)
            {
                items.Add((last & (1 << bit)) != 0);
            }
        }
        return items;
    }

    public List<bool?> ReadNullableBoolList(int count)
    {
        var byteLen = (count + 3) >> 2;
        var start = Offset;
        Skip(byteLen);
        var rem = count & 3;
        if (rem != 0 && (buffer[start + byteLen - 1] >> (rem * 2)) != 0)
        {
            throw new DecodeException("invalid boolean");
        }
        for (var index = 0; index < byteLen; index++)
        {
            var current = buffer[start + index];
            if (((current & 0x55) & ~(current >> 1)) != 0)
            {
                throw new DecodeException("invalid boolean");
            }
        }

        var items = new List<bool?>(count);
        for (var index = 0; index < count; index++)
        {
            var code = (buffer[start + (index >> 2)] >> ((index & 3) * 2)) & 3;
            items.Add(code == 0 ? null : code == 3);
        }
        return items;
    }

    public ReadOnlySpan<byte> ReadPresenceBits(int count)
    {
        var byteLen = (count + 7) >> 3;
        var start = Offset;
        Skip(byteLen);
        var rem = count & 7;
        if (rem != 0 && (buffer[start + byteLen - 1] >> rem) != 0)
        {
            throw new DecodeException("invalid flags");
        }
        return buffer.AsSpan(start, byteLen);
    }

    public List<byte> ReadU8List(int count)
    {
        var start = Offset;
        Skip(count);
        var items = new List<byte>(count);
        for (var index = 0; index < count; index++)
        {
            items.Add(buffer[start + index]);
        }
        return items;
    }

    public List<sbyte> ReadI8List(int count)
    {
        var start = Offset;
        Skip(count);
        var items = new List<sbyte>(count);
        for (var index = 0; index < count; index++)
        {
            items.Add(unchecked((sbyte)buffer[start + index]));
        }
        return items;
    }

    public List<float> ReadF32List(int count)
    {
        var start = Offset;
        Skip(checked(count * 4));
        var items = new List<float>(count);
        var span = buffer.AsSpan(start, count * 4);
        for (var index = 0; index < count; index++)
        {
            var bits = BinaryPrimitives.ReadInt32LittleEndian(span.Slice(index * 4, 4));
            items.Add(BitConverter.Int32BitsToSingle(bits));
        }
        return items;
    }

    public List<double> ReadF64List(int count)
    {
        var start = Offset;
        Skip(checked(count * 8));
        var items = new List<double>(count);
        var span = buffer.AsSpan(start, count * 8);
        for (var index = 0; index < count; index++)
        {
            var bits = BinaryPrimitives.ReadInt64LittleEndian(span.Slice(index * 8, 8));
            items.Add(BitConverter.Int64BitsToDouble(bits));
        }
        return items;
    }

    public List<uint> ReadFixed32List(int count)
    {
        var start = Offset;
        Skip(checked(count * 4));
        var items = new List<uint>(count);
        var span = buffer.AsSpan(start, count * 4);
        for (var index = 0; index < count; index++)
        {
            items.Add(BinaryPrimitives.ReadUInt32LittleEndian(span.Slice(index * 4, 4)));
        }
        return items;
    }

    public List<ulong> ReadFixed64List(int count)
    {
        var start = Offset;
        Skip(checked(count * 8));
        var items = new List<ulong>(count);
        var span = buffer.AsSpan(start, count * 8);
        for (var index = 0; index < count; index++)
        {
            items.Add(BinaryPrimitives.ReadUInt64LittleEndian(span.Slice(index * 8, 8)));
        }
        return items;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public ulong ReadVaruint()
    {
        var position = Offset;
        if (position < End)
        {
            var first = buffer[position];
            if ((first & Continuation) == 0)
            {
                Offset = position + 1;
                return first;
            }
            if (first < 0xc0 && position + 1 < End)
            {
                var value = (uint)(first & 0x3f) | ((ulong)buffer[position + 1] << 6);
                if (value < 128)
                {
                    throw new DecodeException("a non-canonical varuint");
                }
                Offset = position + 2;
                return value;
            }
        }
        return ReadLongVaruint();
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private ulong ReadLongVaruint()
    {
        var first = ReadByte();
        var tail = CountLeadingOnes(first);
        var start = Offset;
        Skip(tail);

        ulong value;
        if (tail == 8)
        {
            value = BinaryPrimitives.ReadUInt64LittleEndian(buffer.AsSpan(start, 8));
        }
        else if (tail == 7)
        {
            value =
                (ulong)BinaryPrimitives.ReadUInt32LittleEndian(buffer.AsSpan(start, 4))
                | ((ulong)buffer[start + 4] << 32)
                | ((ulong)buffer[start + 5] << 40)
                | ((ulong)buffer[start + 6] << 48);
        }
        else
        {
            var payloadBits = 7 - tail;
            ulong rest = 0;
            for (var index = tail - 1; index >= 0; index--)
            {
                rest = (rest << 8) | buffer[start + index];
            }
            value = (uint)(first & ((1 << payloadBits) - 1)) | (rest << payloadBits);
        }

        if (value < MinCanonical[tail])
        {
            throw new DecodeException("a non-canonical varuint");
        }
        return value;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static int CountLeadingOnes(byte value)
    {
        if (value < 0x80)
            return 0;
        if (value < 0xc0)
            return 1;
        if (value < 0xe0)
            return 2;
        if (value < 0xf0)
            return 3;
        if (value < 0xf8)
            return 4;
        if (value < 0xfc)
            return 5;
        if (value < 0xfe)
            return 6;
        return value == 0xfe ? 7 : 8;
    }

    private ulong ReadVaruint(ulong max)
    {
        var value = ReadVaruint();
        if (value > max)
        {
            throw new DecodeException("a number too large");
        }
        return value;
    }

    public int ReadLength() => (int)ReadVaruint(int.MaxValue);

    public int ValidateLength(int length, long min, long max)
    {
        if (Validates)
        {
            FieldValidation.ValidateLength(path, length, min, max);
        }
        return length;
    }

    public string ReadUtf16LeWithUnits(int units)
    {
        var byteLength = checked(units * sizeof(char));
        var start = Offset;
        Skip(byteLength);
        try
        {
            return BinaryWriter.Utf16Le.GetString(buffer, start, byteLength);
        }
        catch (ArgumentException error)
        {
            throw new DecodeException($"a string that isn't UTF-16LE: {error.Message}");
        }
    }

    public string ReadUtf16Le() => ReadUtf16LeWithUnits(ReadLength());

    public string ReadValidatedUtf16LeWithUnits(int units, long min, long max, Pattern? pattern)
    {
        var value = ReadUtf16LeWithUnits(units);
        if (Validates)
        {
            FieldValidation.ValidateText(path, value, min, max, pattern);
        }
        return value;
    }

    public string ReadValidatedUtf16Le(long min, long max, Pattern? pattern) =>
        ReadValidatedUtf16LeWithUnits(ReadLength(), min, max, pattern);

    public string ReadStringWithLength(int length)
    {
        var start = Offset;
        Skip(length);
        return Decode(start, length);
    }

    public string ReadString() => ReadStringWithLength(ReadLength());

    private string Decode(int start, int length)
    {
        try
        {
            return BinaryWriter.Utf8.GetString(buffer, start, length);
        }
        catch (ArgumentException error)
        {
            throw new DecodeException($"a string that isn't UTF-8: {error.Message}");
        }
    }

    public void Enter(int position)
    {
        if (Validates)
        {
            path = FieldValidation.Enter(path, position);
        }
    }

    public void Advance()
    {
        if (Validates)
        {
            FieldValidation.Advance(path);
        }
    }

    public void Exit()
    {
        if (Validates && path != null && path.Count > 0)
        {
            path.RemoveAt(path.Count - 1);
        }
    }

    public int ReadValidatedLength(long min, long max)
    {
        var length = ReadLength();
        if (Validates)
        {
            FieldValidation.ValidateLength(path, length, min, max);
        }
        return length;
    }

    public string ReadValidatedStringWithLength(int length, long min, long max, Pattern? pattern)
    {
        if (!Validates)
        {
            return ReadStringWithLength(length);
        }
        FieldValidation.ValidateLength(path, length, min, max);
        var start = Offset;
        Skip(length);
        FieldValidation.ValidateMatch(path, pattern, buffer, start, Offset);
        return Decode(start, length);
    }

    public string ReadValidatedString(long min, long max, Pattern? pattern) =>
        ReadValidatedStringWithLength(ReadLength(), min, max, pattern);

    public byte[] ReadValidatedBytesWithLength(int length, long min, long max)
    {
        if (Validates)
        {
            FieldValidation.ValidateLength(path, length, min, max);
        }
        return Take(length);
    }

    public byte[] ReadValidatedBytes(long min, long max) =>
        ReadValidatedBytesWithLength(ReadLength(), min, max);

    public long ValidateRange(long value, long min, long max) =>
        Validates ? FieldValidation.ValidateRange(path, value, min, max) : value;

    public ulong ValidateRange(ulong value, ulong min, ulong max) =>
        Validates ? FieldValidation.ValidateRange(path, value, min, max) : value;

    public double ValidateRange(double value, double min, double max) =>
        Validates ? FieldValidation.ValidateRange(path, value, min, max) : value;

    public byte[] ReadBytesWithLength(int length) => Take(length);

    public byte[] ReadBytes() => Take(ReadLength());

    private byte[] Take(int length)
    {
        var start = Offset;
        Skip(length);
        var bytes = new byte[length];
        System.Buffer.BlockCopy(buffer, start, bytes, 0, length);
        return bytes;
    }

    public int ReadChar()
    {
        var value = ReadVaruint();
        if (value > 0x10ffff || (value >= 0xd800 && value <= 0xdfff))
        {
            throw new DecodeException("not a Unicode scalar value");
        }
        return (int)value;
    }

    public byte ReadU8() => ReadByte();

    public sbyte ReadI8() => unchecked((sbyte)ReadByte());

    public ushort ReadU16() => (ushort)ReadVaruint(ushort.MaxValue);

    public uint ReadU32() => (uint)ReadVaruint(uint.MaxValue);

    public ulong ReadU64() => ReadVaruint();

    public short ReadI16()
    {
        var value = DecodeZigzag(ReadVaruint(uint.MaxValue));
        if (value < short.MinValue || value > short.MaxValue)
        {
            throw new DecodeException("a number too large");
        }
        return (short)value;
    }

    public int ReadI32() => (int)DecodeZigzag(ReadVaruint(uint.MaxValue));

    public long ReadI64() => DecodeZigzag(ReadVaruint());

    private static long DecodeZigzag(ulong value) =>
        unchecked((long)(value >> 1) ^ -(long)(value & 1));

    public float ReadF32() => BitConverter.Int32BitsToSingle(unchecked((int)ReadFixed32()));

    public double ReadF64() => BitConverter.Int64BitsToDouble(unchecked((long)ReadFixed64()));

    public ushort ReadFixed16()
    {
        var start = Offset;
        Skip(2);
        return BinaryPrimitives.ReadUInt16LittleEndian(buffer.AsSpan(start, 2));
    }

    public uint ReadFixed32()
    {
        var start = Offset;
        Skip(4);
        return BinaryPrimitives.ReadUInt32LittleEndian(buffer.AsSpan(start, 4));
    }

    public ulong ReadFixed64()
    {
        var start = Offset;
        Skip(8);
        return BinaryPrimitives.ReadUInt64LittleEndian(buffer.AsSpan(start, 8));
    }

    public byte[] TakeAll()
    {
        var bytes = Take(End - Offset);
        return bytes;
    }
}
