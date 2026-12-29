#nullable enable
using System;
using System.Globalization;
using System.Numerics;
using Typeport.Typecast.Json.Read;

namespace Typeport.Typecast.Json.Values;

public static partial class JsonValue
{
    public static readonly IJsonCodec<byte> U8 = new JsonCodec<byte>(
        (writer, value) => writer.WriteInteger(value),
        reader => (byte)ReadIntegralNumber(reader, byte.MinValue, byte.MaxValue)
    );

    public static readonly IJsonCodec<ushort> U16 = new JsonCodec<ushort>(
        (writer, value) => writer.WriteInteger(value),
        reader => (ushort)ReadIntegralNumber(reader, ushort.MinValue, ushort.MaxValue)
    );

    public static readonly IJsonCodec<uint> U32 = new JsonCodec<uint>(
        (writer, value) => writer.WriteInteger(value),
        reader => (uint)ReadIntegralNumber(reader, uint.MinValue, uint.MaxValue)
    );

    public static readonly IJsonCodec<sbyte> I8 = new JsonCodec<sbyte>(
        (writer, value) => writer.WriteInteger(value),
        reader => (sbyte)ReadIntegralNumber(reader, sbyte.MinValue, sbyte.MaxValue)
    );

    public static readonly IJsonCodec<short> I16 = new JsonCodec<short>(
        (writer, value) => writer.WriteInteger(value),
        reader => (short)ReadIntegralNumber(reader, short.MinValue, short.MaxValue)
    );

    public static readonly IJsonCodec<int> I32 = new JsonCodec<int>(
        (writer, value) => writer.WriteInteger(value),
        reader => (int)ReadIntegralNumber(reader, int.MinValue, int.MaxValue)
    );

    /// <summary>Written as a string: JSON readers that parse doubles are exact only up to 2^53.</summary>
    public static readonly IJsonCodec<ulong> U64 = new JsonCodec<ulong>(
        (writer, value) => writer.WriteUInt64String(value),
        ReadUInt64
    );

    /// <summary>Written as a string: JSON readers that parse doubles are exact only up to 2^53.</summary>
    public static readonly IJsonCodec<long> I64 = new JsonCodec<long>(
        (writer, value) => writer.WriteInt64String(value),
        ReadInt64
    );

    public static readonly IJsonCodec<float> F32 = new JsonCodec<float>(
        (writer, value) => writer.WriteSingle(value),
        reader => (float)ReadFinite(reader, float.MaxValue)
    );

    public static readonly IJsonCodec<double> F64 = new JsonCodec<double>(
        (writer, value) => writer.WriteDouble(value),
        reader => ReadFinite(reader, double.MaxValue)
    );

    private const int MaxExactDigits = 18;

    /// <summary>Accepts <c>1.0</c> and <c>1e2</c> as 1 and 100, as <c>JSON.parse</c> does.</summary>
    private static long ReadIntegralNumber(JsonReader reader, long min, long max)
    {
        var span = reader.ReadNumberSpan();
        var start = span.Length > 0 && span[0] == '-' ? 1 : 0;
        var digitCount = span.Length - start;

        if (digitCount > 0 && digitCount <= MaxExactDigits)
        {
            var value = 0L;
            var plain = true;

            for (var position = start; position < span.Length; position++)
            {
                var ch = span[position];
                if (ch is < '0' or > '9')
                {
                    plain = false;
                    break;
                }
                value = value * 10 + (ch - '0');
            }

            if (plain)
            {
                if (start == 1)
                {
                    value = -value;
                }
                if (value < min || value > max)
                {
                    throw reader.Fail("the number is out of range");
                }
                return value;
            }
        }

        return (long)ReadIntegralNumberSlow(reader, span, min, max);
    }

    private static BigInteger ReadIntegralNumberSlow(
        JsonReader reader,
        ReadOnlySpan<char> span,
        BigInteger min,
        BigInteger max
    )
    {
        var hasFloatSyntax = false;
        for (var index = 0; index < span.Length; index++)
        {
            if (span[index] is '.' or 'e' or 'E')
            {
                hasFloatSyntax = true;
                break;
            }
        }

        if (!hasFloatSyntax)
        {
            return ReadBigInteger(reader, span, min, max);
        }

        var number = double.Parse(span, NumberStyles.Float, CultureInfo.InvariantCulture);

        if (double.IsInfinity(number))
        {
            throw reader.Fail("the number is out of range");
        }

        if (Math.Floor(number) != number)
        {
            throw reader.Fail("expected an integer, not a fraction");
        }

        var value = new BigInteger(number);

        if (value < min || value > max)
        {
            throw reader.Fail("the number is out of range");
        }

        return value;
    }

    private static ulong ReadUInt64(JsonReader reader)
    {
        var span = reader.ReadStringSpan();
        var negative = span.Length > 0 && span[0] == '-';
        var start = negative ? 1 : 0;

        if (!IsInteger(span, start))
        {
            throw reader.Fail("expected an integer, not a fraction");
        }

        if (negative)
        {
            if (span.Length == 2 && span[1] == '0')
            {
                return 0UL;
            }
            throw reader.Fail("the number is out of range");
        }

        if (ulong.TryParse(span, NumberStyles.None, CultureInfo.InvariantCulture, out var value))
        {
            return value;
        }

        throw reader.Fail("the number is out of range");
    }

    private static long ReadInt64(JsonReader reader)
    {
        var span = reader.ReadStringSpan();
        var start = span.Length > 0 && span[0] == '-' ? 1 : 0;

        if (!IsInteger(span, start))
        {
            throw reader.Fail("expected an integer, not a fraction");
        }

        if (
            long.TryParse(
                span,
                NumberStyles.AllowLeadingSign,
                CultureInfo.InvariantCulture,
                out var value
            )
        )
        {
            return value;
        }

        throw reader.Fail("the number is out of range");
    }

    private static BigInteger ReadBigInteger(
        JsonReader reader,
        ReadOnlySpan<char> span,
        BigInteger min,
        BigInteger max
    )
    {
        var start = span.Length > 0 && span[0] == '-' ? 1 : 0;

        if (!IsInteger(span, start))
        {
            throw reader.Fail("expected an integer, not a fraction");
        }

        var value = BigInteger.Parse(
            span,
            NumberStyles.AllowLeadingSign,
            CultureInfo.InvariantCulture
        );

        if (value < min || value > max)
        {
            throw reader.Fail("the number is out of range");
        }

        return value;
    }

    private static bool IsInteger(ReadOnlySpan<char> text, int digitStart)
    {
        if (text.Length == digitStart || (text.Length > digitStart + 1 && text[digitStart] == '0'))
        {
            return false;
        }

        for (var position = digitStart; position < text.Length; position++)
        {
            if (text[position] is < '0' or > '9')
            {
                return false;
            }
        }

        return true;
    }

    private static double ReadFinite(JsonReader reader, double max)
    {
        var value = double.Parse(
            reader.ReadNumberSpan(),
            NumberStyles.Float,
            CultureInfo.InvariantCulture
        );

        if (double.IsInfinity(value) || Math.Abs(value) > max)
        {
            throw reader.Fail("the number is out of range");
        }

        return value;
    }
}
