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
    private const byte Payload = 0x7f;
    private const int Shift = 7;
    private const int MaxVaruintBytes = 10;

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

    public byte ReadFlags(byte mask)
    {
        var flags = ReadByte();
        if ((flags & ~mask) != 0)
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
            if (position + 1 < End)
            {
                var second = buffer[position + 1];
                if ((second & Continuation) == 0)
                {
                    Offset = position + 2;
                    return (uint)(first & Payload) | ((ulong)second << Shift);
                }
            }
        }
        return ReadLongVaruint();
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private ulong ReadLongVaruint()
    {
        ulong value = 0;
        for (var index = 0; index < MaxVaruintBytes; index++)
        {
            var current = ReadByte();
            if (index == MaxVaruintBytes - 1 && current > 1)
            {
                throw new DecodeException("a varuint exceeding 64 bits");
            }
            value |= (ulong)(current & Payload) << (Shift * index);
            if ((current & Continuation) == 0)
            {
                return value;
            }
        }
        throw new DecodeException("a varuint exceeding 64 bits");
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

    public string ReadUtf16Le()
    {
        var length = ReadLength();
        var start = Offset;
        Skip(length);
        try
        {
            return BinaryWriter.Utf16Le.GetString(buffer, start, length);
        }
        catch (ArgumentException error)
        {
            throw new DecodeException($"a string that isn't UTF-16LE: {error.Message}");
        }
    }

    public string ReadValidatedUtf16Le(long min, long max, Pattern? pattern)
    {
        var value = ReadUtf16Le();
        if (Validates)
        {
            FieldValidation.ValidateText(path, value, min, max, pattern);
        }
        return value;
    }

    public string ReadString()
    {
        var length = ReadLength();
        var start = Offset;
        Skip(length);
        return Decode(start, length);
    }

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

    public string ReadValidatedString(long min, long max, Pattern? pattern)
    {
        if (!Validates)
        {
            return ReadString();
        }
        var length = ReadLength();
        FieldValidation.ValidateLength(path, length, min, max);
        var start = Offset;
        Skip(length);
        FieldValidation.ValidateMatch(path, pattern, buffer, start, Offset);
        return Decode(start, length);
    }

    public byte[] ReadValidatedBytes(long min, long max)
    {
        if (!Validates)
        {
            return ReadBytes();
        }
        var length = ReadLength();
        FieldValidation.ValidateLength(path, length, min, max);
        return Take(length);
    }

    public long ValidateRange(long value, long min, long max) =>
        Validates ? FieldValidation.ValidateRange(path, value, min, max) : value;

    public ulong ValidateRange(ulong value, ulong min, ulong max) =>
        Validates ? FieldValidation.ValidateRange(path, value, min, max) : value;

    public double ValidateRange(double value, double min, double max) =>
        Validates ? FieldValidation.ValidateRange(path, value, min, max) : value;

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
