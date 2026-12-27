#nullable enable
using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Text;
using Typeport.Typecast.Binary.Values;
using Typeport.Typecast.Core.Imports;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Typecast.Binary.Write;

public sealed class BinaryWriter
{
    public const ushort NewestMinor = ushort.MaxValue;

    private const int GrowthFactor = 2;
    private const byte Continuation = 0x80;
    private const byte Payload = 0x7f;
    private const int Shift = 7;

    public static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);
    internal static readonly UnicodeEncoding Utf16Le = new UnicodeEncoding(false, false, true);

    private byte[] buffer;
    private int maxCapacity = int.MaxValue;
    private int offset;
    private List<int>? path;

    public BinaryWriter(int capacity = 256)
    {
        buffer = new byte[Math.Max(capacity, 16)];
    }

    private sealed class CapacityExceededException : Exception { }

    public static byte[]? EncodeBounded(int limit, Action<BinaryWriter> encode)
    {
        if (limit < 0)
            throw new ArgumentOutOfRangeException(nameof(limit));
        // A varuint reserves ten bytes even when its encoded length is one.
        var capacity = (int)Math.Min(int.MaxValue, (long)limit + 10);
        var writer = new BinaryWriter(Math.Min(capacity, 256)) { maxCapacity = capacity };
        try
        {
            encode(writer);
        }
        catch (CapacityExceededException)
        {
            return null;
        }
        return writer.Size > limit ? null : writer.ToArray();
    }

    public ushort Minor { get; set; } = NewestMinor;

    public ushort EnterImportMinor(params ushort[] minors)
    {
        var importerMinor = Minor;
        Minor = new ImportMinorMapping(minors).Resolve(importerMinor);
        return importerMinor;
    }

    public bool Validates { get; private set; }

    public int Size => offset;

    public byte[] Buffer => buffer;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private void Reserve(int length)
    {
        if ((uint)(buffer.Length - offset) < (uint)length)
        {
            Grow(length);
        }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private void Grow(int length)
    {
        var end = checked(offset + length);
        if (end > maxCapacity)
            throw new CapacityExceededException();
        var capacity = buffer.Length;
        while (capacity < end)
        {
            capacity = capacity > int.MaxValue / GrowthFactor ? end : capacity * GrowthFactor;
        }
        Array.Resize(ref buffer, Math.Min(capacity, maxCapacity));
    }

    public void WriteByte(byte value)
    {
        Reserve(1);
        buffer[offset++] = value;
    }

    public void WriteRaw(byte[] value) => WriteRaw(value, 0, value.Length);

    public void WriteRaw(byte[] source, int start, int end)
    {
        var length = end - start;
        Reserve(length);
        System.Buffer.BlockCopy(source, start, buffer, offset, length);
        offset += length;
    }

    public void Validate(bool validates)
    {
        Validates = validates;
        path?.Clear();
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

    public void WriteValidatedLength(int length, long min, long max)
    {
        if (Validates)
        {
            FieldValidation.ValidateLength(path, length, min, max);
        }
        WriteLength(length);
    }

    public void WriteValidatedString(string value, long min, long max, Pattern? pattern)
    {
        // An unbounded writer exposes its buffer. Check a pattern before changing any bytes.
        if (maxCapacity == int.MaxValue && Validates && pattern != null)
        {
            var bytes = Utf8.GetBytes(value);
            FieldValidation.ValidateLength(path, bytes.Length, min, max);
            FieldValidation.ValidateMatch(path, pattern, bytes, 0, bytes.Length);
            WriteBytes(bytes);
            return;
        }
        var size = Utf8.GetByteCount(value);
        if (Validates)
            FieldValidation.ValidateLength(path, size, min, max);
        WriteUtf8(value, size, Validates ? pattern : null);
    }

    public void WriteValidatedBytes(byte[] value, long min, long max)
    {
        if (Validates)
        {
            FieldValidation.ValidateLength(path, value.Length, min, max);
        }
        WriteBytes(value);
    }

    public long ValidateRange(long value, long min, long max) =>
        Validates ? FieldValidation.ValidateRange(path, value, min, max) : value;

    public ulong ValidateRange(ulong value, ulong min, ulong max) =>
        Validates ? FieldValidation.ValidateRange(path, value, min, max) : value;

    public double ValidateRange(double value, double min, double max) =>
        Validates ? FieldValidation.ValidateRange(path, value, min, max) : value;

    public void WriteBytes(byte[] value)
    {
        WriteLength(value.Length);
        WriteRaw(value);
    }

    public void WriteBool(bool value) => WriteByte(value ? (byte)1 : (byte)0);

    public void WriteVaruint(ulong value)
    {
        Reserve(10);
        while (value >= Continuation)
        {
            buffer[offset++] = (byte)((value & Payload) | Continuation);
            value >>= Shift;
        }
        buffer[offset++] = (byte)value;
    }

    public void WriteLength(int length)
    {
        if (length < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(length));
        }
        WriteVaruint((ulong)length);
    }

    public void WriteUtf16Le(string value)
    {
        var length = checked(value.Length * sizeof(char));
        WriteLength(length);
        Reserve(length);
        offset += Utf16Le.GetBytes(value, 0, value.Length, buffer, offset);
    }

    public void WriteValidatedUtf16Le(string value, long min, long max, Pattern? pattern)
    {
        if (maxCapacity != int.MaxValue && value.Length > (maxCapacity - offset) / sizeof(char))
            throw new CapacityExceededException();
        if (Validates)
        {
            FieldValidation.ValidateText(path, value, min, max, pattern);
        }
        WriteUtf16Le(value);
    }

    public void WriteString(string value) => WriteUtf8(value, Utf8.GetByteCount(value), null);

    private void WriteUtf8(string value, int size, Pattern? pattern)
    {
        WriteLength(size);
        Reserve(size);
        Utf8.GetBytes(value, 0, value.Length, buffer, offset);
        if (pattern != null)
            FieldValidation.ValidateMatch(path, pattern, buffer, offset, offset + size);
        offset += size;
    }

    public void WriteChar(int value)
    {
        if (value < 0 || value > 0x10ffff || (value >= 0xd800 && value <= 0xdfff))
        {
            throw new ArgumentOutOfRangeException(
                nameof(value),
                $"{value} is not a Unicode scalar value"
            );
        }
        WriteVaruint((ulong)value);
    }

    public void WriteU8(byte value) => WriteByte(value);

    public void WriteI8(sbyte value) => WriteByte(unchecked((byte)value));

    public void WriteU16(ushort value) => WriteVaruint(value);

    public void WriteU32(uint value) => WriteVaruint(value);

    public void WriteU64(ulong value) => WriteVaruint(value);

    public void WriteI16(short value) =>
        WriteVaruint(unchecked((uint)((value << 1) ^ (value >> 31))));

    public void WriteI32(int value) =>
        WriteVaruint(unchecked((uint)((value << 1) ^ (value >> 31))));

    public void WriteI64(long value) =>
        WriteVaruint(unchecked((ulong)((value << 1) ^ (value >> 63))));

    public void WriteF32(float value) =>
        WriteFixed32(unchecked((uint)BitConverter.SingleToInt32Bits(value)));

    public void WriteF64(double value) =>
        WriteFixed64(unchecked((ulong)BitConverter.DoubleToInt64Bits(value)));

    public void WriteFixed32(uint value)
    {
        Reserve(4);
        BinaryPrimitives.WriteUInt32LittleEndian(buffer.AsSpan(offset, 4), value);
        offset += 4;
    }

    public void WriteFixed64(ulong value)
    {
        Reserve(8);
        BinaryPrimitives.WriteUInt64LittleEndian(buffer.AsSpan(offset, 8), value);
        offset += 8;
    }

    public void FinishLength(int position)
    {
        var length = offset - position - 1;
        if (length < Continuation)
        {
            buffer[position] = (byte)length;
            return;
        }
        var size = 1;
        for (var bits = length >> Shift; bits > 0; bits >>= Shift)
        {
            size++;
        }
        var end = offset;
        Reserve(size - 1);
        System.Buffer.BlockCopy(buffer, position + 1, buffer, position + size, end - position - 1);
        var remainder = length;
        for (var index = position; index < position + size - 1; index++)
        {
            buffer[index] = (byte)((remainder & Payload) | Continuation);
            remainder >>= Shift;
        }
        buffer[position + size - 1] = (byte)remainder;
        offset = end + size - 1;
    }

    public void Truncate(int length) => offset = Math.Min(offset, length);

    public void Reset() => offset = 0;

    public byte[] ToArray()
    {
        var bytes = new byte[offset];
        System.Buffer.BlockCopy(buffer, 0, bytes, 0, offset);
        return bytes;
    }
}
