#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Numerics;
using System.Text;
using Typeport.Typecast.Json.Read;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Typecast.Json.Values;

public static partial class JsonValue
{
    public static readonly IJsonCodec<byte> U8 = CreateIntegerCodec(
        byte.MinValue,
        byte.MaxValue,
        value => (byte)value
    );

    public static readonly IJsonCodec<ushort> U16 = CreateIntegerCodec(
        ushort.MinValue,
        ushort.MaxValue,
        value => (ushort)value
    );

    public static readonly IJsonCodec<uint> U32 = CreateIntegerCodec(
        uint.MinValue,
        uint.MaxValue,
        value => (uint)value
    );

    public static readonly IJsonCodec<sbyte> I8 = CreateIntegerCodec(
        sbyte.MinValue,
        sbyte.MaxValue,
        value => (sbyte)value
    );

    public static readonly IJsonCodec<short> I16 = CreateIntegerCodec(
        short.MinValue,
        short.MaxValue,
        value => (short)value
    );

    public static readonly IJsonCodec<int> I32 = CreateIntegerCodec(
        int.MinValue,
        int.MaxValue,
        value => (int)value
    );

    /// <summary>Written as a string: JSON readers that parse doubles are exact only up to 2^53.</summary>
    public static readonly IJsonCodec<ulong> U64 = CreateWideIntegerCodec(
        ulong.MinValue,
        ulong.MaxValue,
        value => (ulong)value
    );

    /// <summary>Written as a string: JSON readers that parse doubles are exact only up to 2^53.</summary>
    public static readonly IJsonCodec<long> I64 = CreateWideIntegerCodec(
        long.MinValue,
        long.MaxValue,
        value => (long)value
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

    private static IJsonCodec<T> CreateIntegerCodec<T>(long min, long max, Func<long, T> convert)
        where T : IConvertible =>
        new JsonCodec<T>(
            (writer, value) => writer.WriteInteger(value.ToInt64(CultureInfo.InvariantCulture)),
            reader => convert((long)ReadIntegralNumber(reader, reader.ReadNumber(), min, max))
        );

    private static IJsonCodec<T> CreateWideIntegerCodec<T>(
        BigInteger min,
        BigInteger max,
        Func<BigInteger, T> convert
    )
        where T : IFormattable =>
        new JsonCodec<T>(
            (writer, value) =>
                writer.WriteString(value.ToString(null, CultureInfo.InvariantCulture)),
            reader => convert(ReadInteger(reader, reader.ReadString(), min, max))
        );

    /// <summary>Accepts <c>1.0</c> and <c>1e2</c> as 1 and 100, as <c>JSON.parse</c> does.</summary>
    private static BigInteger ReadIntegralNumber(
        JsonReader reader,
        string text,
        BigInteger min,
        BigInteger max
    )
    {
        if (text.IndexOfAny(['.', 'e', 'E']) < 0)
        {
            return ReadInteger(reader, text, min, max);
        }

        var number = double.Parse(text, NumberStyles.Float, CultureInfo.InvariantCulture);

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

    private static BigInteger ReadInteger(
        JsonReader reader,
        string text,
        BigInteger min,
        BigInteger max
    )
    {
        var start = text.Length > 0 && text[0] == '-' ? 1 : 0;

        if (!IsInteger(text, start))
        {
            throw reader.Fail("expected an integer, not a fraction");
        }

        var value =
            text.Length - start <= MaxExactDigits
                ? ParseDigits(text, start)
                : BigInteger.Parse(
                    text,
                    NumberStyles.AllowLeadingSign,
                    CultureInfo.InvariantCulture
                );

        if (value < min || value > max)
        {
            throw reader.Fail("the number is out of range");
        }

        return value;
    }

    private static long ParseDigits(string text, int digitStart)
    {
        var value = 0L;

        for (var position = digitStart; position < text.Length; position++)
        {
            value = value * 10 + (text[position] - '0');
        }

        return digitStart == 1 ? -value : value;
    }

    private static bool IsInteger(string text, int digitStart)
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
            reader.ReadNumber(),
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
