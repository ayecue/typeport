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
    public static readonly IJsonCodec<bool> Bool = new JsonCodec<bool>(
        (writer, value) => writer.WriteBool(value),
        reader => reader.ReadBool()
    );

    /// <summary>Encodes a code point as a one-character string.</summary>
    public static readonly IJsonCodec<int> Char = new JsonCodec<int>(
        (writer, value) => writer.WriteString(char.ConvertFromUtf32(value)),
        ReadChar
    );

    public static readonly IJsonCodec<string> String = new JsonCodec<string>(
        (writer, value) => writer.WriteString(value),
        reader => reader.ReadString()
    );

    /// <summary>Written as a base64 string.</summary>
    public static readonly IJsonCodec<byte[]> Bytes = new JsonCodec<byte[]>(
        (writer, value) => writer.WriteBase64(value),
        ReadBytes
    );

    private static readonly UTF8Encoding Utf8 = new(false, false);

    private static int ReadChar(JsonReader reader)
    {
        var text = reader.ReadString();
        var length = text.Length > 1 && char.IsSurrogatePair(text, 0) ? 2 : 1;

        if (text.Length != length)
        {
            throw reader.Fail("expected exactly one character");
        }

        return char.ConvertToUtf32(text, 0);
    }

    private static byte[] ReadBytes(JsonReader reader)
    {
        var span = reader.ReadStringSpan();
        if (span.IsEmpty)
        {
            return Array.Empty<byte>();
        }
        if ((span.Length & 3) == 0)
        {
            var padding = 0;
            if (span[span.Length - 1] == '=')
            {
                padding = 1;
                if (span.Length >= 2 && span[span.Length - 2] == '=')
                {
                    padding = 2;
                }
            }
            var exactLength = (span.Length >> 2) * 3 - padding;
            if (exactLength >= 0)
            {
                var bytes = new byte[exactLength];
                if (
                    Convert.TryFromBase64Chars(span, bytes, out var written)
                    && written == exactLength
                )
                {
                    return bytes;
                }
            }
        }
        try
        {
            return Convert.FromBase64String(span.ToString());
        }
        catch (FormatException)
        {
            throw reader.Fail("the string isn't base64");
        }
    }
}
