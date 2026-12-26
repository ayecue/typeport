#nullable enable
using System;
using System.Globalization;
using System.Security.Cryptography;

namespace Typeport.Duplex.IO.Http;

public static class Headers
{
    public const string Transport = "duplex-transport";
    public const string Received = "duplex-received";
    public const string Binary = "application/octet-stream";

    public static byte[] CreateRandomBytes()
    {
        var bytes = new byte[16];
        RandomNumberGenerator.Fill(bytes);
        return bytes;
    }

    public static string CreateId() =>
        BitConverter.ToString(CreateRandomBytes()).Replace("-", "").ToLowerInvariant();

    public static string? ParseId(string? value)
    {
        if (value == null || value.Length != 32)
            return null;
        foreach (var c in value)
            if (!Uri.IsHexDigit(c))
                return null;
        return value.ToLowerInvariant();
    }

    public static string FormatCursor(ulong sequence) =>
        sequence.ToString(CultureInfo.InvariantCulture);

    /// <summary>Null selects the start of the backlog without acknowledging anything.</summary>
    public static ulong? ParseCursor(string? value)
    {
        var digits = value.AsSpan().Trim();
        if (!digits.IsEmpty && digits[0] == '+')
            digits = digits.Slice(1);
        if (digits.IsEmpty)
            return null;
        ulong result = 0;
        foreach (var c in digits)
        {
            var digit = (uint)(c - '0');
            if (digit > 9 || result > (ulong.MaxValue - digit) / 10)
                return null;
            result = result * 10 + digit;
        }
        return result;
    }
}
