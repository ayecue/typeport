#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Termbase.Write;

namespace Typeport.Typecast.Termbase.Read;

public sealed class TermbaseReader
{
    private const int First = 0x4000;
    private const int Count = 0x8000;
    private const int Continuation = 0x4000;
    private const int Payload = 0x3fff;
    private const int PayloadBits = 14;
    private const int UnitBits = 15;

    private readonly string values;
    private readonly string buffer;
    private readonly List<object> path = new List<object>();
    private int valuePosition;
    private bool hasValues;
    private int bufferPosition;

    public TermbaseReader(string values, string buffer)
    {
        this.values = values;
        this.buffer = buffer;
        hasValues = values.Length > 0;
    }

    public ushort Minor { get; set; } = TermbaseWriter.NewestMinor;

    public int UnreadValues => hasValues ? (values.Length - valuePosition + 1) / 2 : 0;

    public void EnterField(string name) => path.Add(name);

    public void EnterItem(int index) => path.Add(index);

    public void Exit() => path.RemoveAt(path.Count - 1);

    public void VerifyEnd()
    {
        if (hasValues)
        {
            throw new FieldException(null, "the numbers continue after the last value");
        }
        if (bufferPosition < buffer.Length)
        {
            throw new FieldException(null, "the strings continue after the last string");
        }
    }

    public bool ReadBool() => ReadInteger(0, 1) == 1;

    public byte ReadU8() => (byte)ReadInteger(byte.MinValue, byte.MaxValue);

    public ushort ReadU16() => (ushort)ReadInteger(ushort.MinValue, ushort.MaxValue);

    public uint ReadU32() => (uint)ReadInteger(uint.MinValue, uint.MaxValue);

    public ulong ReadU64() => (ulong)ReadInteger(ulong.MinValue, ulong.MaxValue);

    public sbyte ReadI8() => (sbyte)ReadInteger(sbyte.MinValue, sbyte.MaxValue);

    public short ReadI16() => (short)ReadInteger(short.MinValue, short.MaxValue);

    public int ReadI32() => (int)ReadInteger(int.MinValue, int.MaxValue);

    public long ReadI64() => (long)ReadInteger(long.MinValue, long.MaxValue);

    public int ReadLength() => (int)ReadInteger(0, uint.MaxValue);

    public string ReadString()
    {
        var text = Escape.Read(TakeText(ReadLength()), out var unknown);
        if (text == null)
        {
            throw CreateException(
                unknown == null ? "ends inside an escape" : $"has the unknown escape \"{unknown}\""
            );
        }
        return text;
    }

    public List<byte> ReadUnitsU8() => ReadUnits(byte.MaxValue, value => (byte)value);

    public List<ushort> ReadUnitsU16() => ReadUnits(ushort.MaxValue, value => (ushort)value);

    public List<uint> ReadUnitsU32() => ReadUnits(uint.MaxValue, value => (uint)value);

    /// <summary>
    /// <paramref name="count"/> bytes packed 15 bits per unit, low bits first, as the Rust TermbaseWriter writes them.
    /// </summary>
    public byte[] ReadPackedBytes(int count)
    {
        var bytes = new List<byte>(Math.Min(count, (buffer.Length - bufferPosition) * 2));
        var bits = 0;
        var length = 0;
        while (bytes.Count < count)
        {
            if (length < 8)
            {
                if (bufferPosition >= buffer.Length)
                {
                    throw new DecodeException("unexpected end of input");
                }
                var unit = buffer[bufferPosition] - First;
                if ((uint)unit >= Count)
                {
                    throw new DecodeException("an invalid character");
                }
                bufferPosition++;
                bits |= unit << length;
                length += UnitBits;
            }
            bytes.Add((byte)(bits & 0xff));
            bits >>= 8;
            length -= 8;
        }
        return bytes.ToArray();
    }

    public FieldException CreateException(string problem)
    {
        var message = new StringBuilder();
        for (var index = 0; index < path.Count; index++)
        {
            switch (path[index])
            {
                case string name when index == 0:
                    message.Append(name);
                    break;
                case string name:
                    message.Append('.').Append(name);
                    break;
                case int item:
                    message
                        .Append('[')
                        .Append(item.ToString(CultureInfo.InvariantCulture))
                        .Append(']');
                    break;
            }
        }
        if (message.Length == 0)
        {
            message.Append("the next value");
        }
        message.Append(' ').Append(problem);
        return new FieldException(null, message.ToString());
    }

    /// <summary>
    /// A finite number in the printed forms: an integer (<c>-12</c>), a decimal (<c>12.5</c>) or the exponent form
    /// (<c>1.234568E+010</c>, <c>5.000000E-07</c>), rounded to the nearest double.
    /// </summary>
    public double ReadF64()
    {
        var token = TakeNumber();
        if (!FloatText.TryParse(token, out var value))
        {
            throw CreateException($"is \"{token}\", not a number");
        }
        if (double.IsInfinity(value))
        {
            throw CreateException($"is {token}, outside the finite numbers");
        }
        return value;
    }

    private string TakeNumber()
    {
        if (!hasValues)
        {
            throw CreateException("is missing");
        }
        var end = values.IndexOf(',', valuePosition);
        string token;
        if (end < 0)
        {
            token = values.Substring(valuePosition);
            valuePosition = values.Length;
            hasValues = false;
        }
        else
        {
            token = values.Substring(valuePosition, end - valuePosition);
            valuePosition = end + 1;
        }
        return token;
    }

    private decimal ReadInteger(decimal min, decimal max)
    {
        var token = TakeNumber();
        var digits = token.StartsWith("-", StringComparison.Ordinal) ? token.Substring(1) : token;
        if (IsDigits(digits))
        {
            if (
                decimal.TryParse(
                    token,
                    NumberStyles.AllowLeadingSign,
                    CultureInfo.InvariantCulture,
                    out var number
                )
                && number >= min
                && number <= max
            )
            {
                return number;
            }
            throw CreateException(
                $"is {token}, outside {min.ToString(CultureInfo.InvariantCulture)} to {max.ToString(CultureInfo.InvariantCulture)}"
            );
        }
        var point = digits.IndexOf('.');
        if (
            point >= 0
            && IsDigits(digits.Substring(0, point))
            && IsDigits(digits.Substring(point + 1))
        )
        {
            throw CreateException($"is {token}, not an integer");
        }
        throw CreateException($"is \"{token}\", not a number");
    }

    private List<T> ReadUnits<T>(ulong max, Func<ulong, T> convert)
    {
        var text = TakeText(ReadLength());
        var values = new List<T>(text.Length);
        ulong value = 0;
        var shift = 0;
        foreach (var character in text)
        {
            var unit = character - First;
            if ((uint)unit >= Count)
            {
                throw CreateException("has a character outside the termbase units");
            }
            value |= (ulong)(unit & Payload) << shift;
            if ((unit & Continuation) == 0)
            {
                if (value > max)
                {
                    throw CreateException(
                        $"has the value {value.ToString(CultureInfo.InvariantCulture)}, too large for its items"
                    );
                }
                values.Add(convert(value));
                value = 0;
                shift = 0;
            }
            else if (shift >= 64 - PayloadBits)
            {
                throw CreateException("has a unit value of more than 64 bits");
            }
            else
            {
                shift += PayloadBits;
            }
        }
        if (shift > 0)
        {
            throw CreateException("ends inside a unit value");
        }
        return values;
    }

    private string TakeText(int length)
    {
        if (length > buffer.Length - bufferPosition)
        {
            throw CreateException($"is {length} characters long, past the end of the strings");
        }
        var end = bufferPosition + length;
        if (
            length > 0
            && char.IsHighSurrogate(buffer[end - 1])
            && end < buffer.Length
            && char.IsLowSurrogate(buffer[end])
        )
        {
            throw CreateException($"is {length} characters long, which splits a character");
        }
        var text = buffer.Substring(bufferPosition, length);
        bufferPosition = end;
        return text;
    }

    private static bool IsDigits(string text)
    {
        if (text.Length == 0)
        {
            return false;
        }
        foreach (var character in text)
        {
            if (character < '0' || character > '9')
            {
                return false;
            }
        }
        return true;
    }
}
