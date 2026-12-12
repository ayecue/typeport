#nullable enable
using System;
using System.Globalization;
using System.Text;

namespace Typeport.Typecast.Termbase;

/// <summary>
/// The text of an <c>f64</c>: read in the printed forms (<c>-?digits(.digits)?(E[+-]digits)?</c>)
/// and written as the shortest decimal that reads back as the same double, without an exponent, as Rust writes it.
/// </summary>
public static class FloatText
{
    private static readonly double[] Powers =
    {
        1e0,
        1e1,
        1e2,
        1e3,
        1e4,
        1e5,
        1e6,
        1e7,
        1e8,
        1e9,
        1e10,
        1e11,
        1e12,
        1e13,
        1e14,
        1e15,
        1e16,
        1e17,
        1e18,
        1e19,
        1e20,
        1e21,
        1e22,
    };

    /// <summary>
    /// Uses one exact operation for up to 15 significant digits and a power of ten within ±22, avoiding Mono's
    /// rounding errors; other texts use the runtime's parser.
    /// </summary>
    public static bool TryParse(string text, out double value)
    {
        value = 0;
        if (!IsNumber(text))
        {
            return false;
        }
        var isNegative = text[0] == '-';
        var magnitude = isNegative ? text.Substring(1) : text;
        var mark = magnitude.IndexOf('E');
        var mantissa = mark >= 0 ? magnitude.Substring(0, mark) : magnitude;
        var point = mantissa.IndexOf('.');
        var digits = point >= 0 ? mantissa.Remove(point, 1) : mantissa;
        var fractionLength = point >= 0 ? mantissa.Length - point - 1 : 0;
        var significant = digits.TrimStart('0');
        var zeroCount = significant.Length - significant.TrimEnd('0').Length;
        significant = significant.TrimEnd('0');
        // At most 4 exponent digits after its sign, so the exponent fits an int.
        if (significant.Length <= 15 && (mark < 0 || magnitude.Length - mark - 2 <= 4))
        {
            var exponent =
                mark >= 0
                    ? int.Parse(
                        magnitude.Substring(mark + 1),
                        NumberStyles.AllowLeadingSign,
                        CultureInfo.InvariantCulture
                    )
                    : 0;
            var scale = exponent - fractionLength + zeroCount;
            var integer =
                significant.Length == 0
                    ? 0L
                    : long.Parse(significant, CultureInfo.InvariantCulture);
            if (integer == 0)
            {
                value = isNegative ? -0.0 : 0.0;
                return true;
            }
            if (scale >= -22 && scale <= 22)
            {
                value = scale >= 0 ? integer * Powers[scale] : integer / Powers[-scale];
                value = isNegative ? -value : value;
                return true;
            }
        }
        value = double.Parse(text, NumberStyles.Float, CultureInfo.InvariantCulture);
        return true;
    }

    public static string Write(double value)
    {
        if (value == 0)
        {
            // Mono's "R" writes -0 as 0.
            return 1 / value < 0 ? "-0" : "0";
        }
        var text = value.ToString("R", CultureInfo.InvariantCulture);
        var isNegative = text.StartsWith("-", StringComparison.Ordinal);
        var magnitude = isNegative ? text.Substring(1) : text;
        var mark = magnitude.IndexOf('E');
        var exponent =
            mark >= 0
                ? int.Parse(
                    magnitude.Substring(mark + 1),
                    NumberStyles.AllowLeadingSign,
                    CultureInfo.InvariantCulture
                )
                : 0;
        var mantissa = mark >= 0 ? magnitude.Substring(0, mark) : magnitude;
        var point = mantissa.IndexOf('.');
        var digits = point >= 0 ? mantissa.Remove(point, 1) : mantissa;
        var integerLength = (point >= 0 ? point : mantissa.Length) + exponent;
        var result = new StringBuilder();
        if (isNegative)
        {
            result.Append('-');
        }
        if (integerLength <= 0)
        {
            result.Append("0.").Append('0', -integerLength).Append(digits.TrimEnd('0'));
        }
        else if (integerLength >= digits.Length)
        {
            result.Append(digits).Append('0', integerLength - digits.Length);
        }
        else
        {
            var fraction = digits.Substring(integerLength).TrimEnd('0');
            result.Append(digits, 0, integerLength);
            if (fraction.Length > 0)
            {
                result.Append('.').Append(fraction);
            }
        }
        return result.ToString();
    }

    /// <summary><c>-?digits(.digits)?(E[+-]digits)?</c>.</summary>
    private static bool IsNumber(string text)
    {
        var magnitude = text.StartsWith("-", StringComparison.Ordinal) ? text.Substring(1) : text;
        var mark = magnitude.IndexOf('E');
        var mantissa = mark >= 0 ? magnitude.Substring(0, mark) : magnitude;
        if (mark >= 0)
        {
            var exponent = magnitude.Substring(mark + 1);
            if (
                exponent.Length < 2
                || (exponent[0] != '+' && exponent[0] != '-')
                || !IsDigits(exponent.Substring(1))
            )
            {
                return false;
            }
        }
        var point = mantissa.IndexOf('.');
        return point >= 0
            ? IsDigits(mantissa.Substring(0, point)) && IsDigits(mantissa.Substring(point + 1))
            : IsDigits(mantissa);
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
