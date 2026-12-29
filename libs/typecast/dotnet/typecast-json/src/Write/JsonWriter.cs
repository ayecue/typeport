#nullable enable
using System;
using System.Buffers.Text;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using Typeport.Typecast.Core.Imports;
using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
#if NET8_0_OR_GREATER
using System.Runtime.InteropServices;
using System.Runtime.Intrinsics;
#endif

namespace Typeport.Typecast.Json.Write;

/// <summary>Writes no whitespace and no raw newline.</summary>
public sealed class JsonWriter
{
    private const int InitialCapacity = 256;
    private const int ShortStringThreshold = 64;
    private const string HexDigits = "0123456789abcdef";

    private static readonly UTF8Encoding Utf8 = new(false, true);

    private byte[] buffer = new byte[InitialCapacity];
    private int offset;

    /// <summary>Per open container up to depth 64: whether the next element needs a comma.</summary>
    private ulong commaBits;
    private int depth;
    private List<bool>? extraCommas;
    private bool hasKey;

    public ushort Minor { get; set; } = JsonReader.NewestMinor;

    public ushort EnterImportMinor(params ushort[] minors)
    {
        var importerMinor = Minor;
        Minor = new ImportMinorMapping(minors).Resolve(importerMinor);
        return importerMinor;
    }

    public void BeginObject()
    {
        BeginValue();
        WriteAsciiByte((byte)'{');
        PushContainer();
    }

    public void EndObject()
    {
        PopContainer();
        WriteAsciiByte((byte)'}');
    }

    public void BeginArray()
    {
        BeginValue();
        WriteAsciiByte((byte)'[');
        PushContainer();
    }

    public void EndArray()
    {
        PopContainer();
        WriteAsciiByte((byte)']');
    }

    public void WriteKey(string key)
    {
        BeginValue();
        WriteStringLiteralBytes(key, appendColon: true);
        hasKey = true;
    }

    public void WriteNull()
    {
        BeginValue();
        Reserve(4);
        buffer[offset++] = (byte)'n';
        buffer[offset++] = (byte)'u';
        buffer[offset++] = (byte)'l';
        buffer[offset++] = (byte)'l';
    }

    public void WriteBool(bool value)
    {
        BeginValue();
        if (value)
        {
            Reserve(4);
            buffer[offset++] = (byte)'t';
            buffer[offset++] = (byte)'r';
            buffer[offset++] = (byte)'u';
            buffer[offset++] = (byte)'e';
        }
        else
        {
            Reserve(5);
            buffer[offset++] = (byte)'f';
            buffer[offset++] = (byte)'a';
            buffer[offset++] = (byte)'l';
            buffer[offset++] = (byte)'s';
            buffer[offset++] = (byte)'e';
        }
    }

    public void WriteString(string value)
    {
        BeginValue();
        WriteStringLiteralBytes(value, appendColon: false);
    }

    public void WriteInteger(long value)
    {
        BeginValue();
        Reserve(21);
        Utf8Formatter.TryFormat(value, buffer.AsSpan(offset), out var written);
        offset += written;
    }

    internal void WriteInt64String(long value)
    {
        BeginValue();
        Reserve(23);
        buffer[offset++] = (byte)'"';
        Utf8Formatter.TryFormat(value, buffer.AsSpan(offset), out var written);
        offset += written;
        buffer[offset++] = (byte)'"';
    }

    internal void WriteUInt64String(ulong value)
    {
        BeginValue();
        Reserve(23);
        buffer[offset++] = (byte)'"';
        Utf8Formatter.TryFormat(value, buffer.AsSpan(offset), out var written);
        offset += written;
        buffer[offset++] = (byte)'"';
    }

    internal void WriteBase64(byte[] value)
    {
        BeginValue();
        var encodedLength = Base64.GetMaxEncodedToUtf8Length(value.Length);
        Reserve(checked(encodedLength + 2));
        buffer[offset++] = (byte)'"';
        if (value.Length > 0)
        {
            Base64.EncodeToUtf8(
                value,
                buffer.AsSpan(offset, encodedLength),
                out _,
                out var written
            );
            offset += written;
        }
        buffer[offset++] = (byte)'"';
    }

    public void WriteDouble(double value)
    {
        if (double.IsNaN(value) || double.IsInfinity(value))
        {
            throw new JsonEncodeException(JsonEncodeFailure.NonFinite);
        }

        BeginValue();
        Span<char> chars = stackalloc char[32];
        if (value.TryFormat(chars, out var written, "R", CultureInfo.InvariantCulture))
        {
            WriteAsciiSpan(chars.Slice(0, written));
        }
        else
        {
            WriteAsciiString(value.ToString("R", CultureInfo.InvariantCulture));
        }
    }

    public void WriteSingle(float value)
    {
        if (float.IsNaN(value) || float.IsInfinity(value))
        {
            throw new JsonEncodeException(JsonEncodeFailure.NonFinite);
        }

        BeginValue();
        Span<char> chars = stackalloc char[32];
        if (value.TryFormat(chars, out var written, "R", CultureInfo.InvariantCulture))
        {
            WriteAsciiSpan(chars.Slice(0, written));
        }
        else
        {
            WriteAsciiString(value.ToString("R", CultureInfo.InvariantCulture));
        }
    }

    public string GetText() => Utf8.GetString(buffer, 0, offset);

    public byte[] ToBytes()
    {
        var result = new byte[offset];
        Buffer.BlockCopy(buffer, 0, result, 0, offset);
        return result;
    }

    public void Clear()
    {
        offset = 0;
        commaBits = 0;
        depth = 0;
        extraCommas?.Clear();
        hasKey = false;
    }

    /// <summary>Escapes the string as <c>JSON.stringify</c> does.</summary>
    public static string FormatStringLiteral(string value)
    {
        var index = FindSpecialCharacter(value, 0);

        if (index == value.Length)
        {
            return string.Concat("\"", value, "\"");
        }

        var literal = new char[value.Length + 16];
        var length = 0;

        literal[length++] = '"';
        value.CopyTo(0, literal, length, index);
        length += index;

        while (index < value.Length)
        {
            var character = value[index];

            if (character >= ' ' && character != '"' && character != '\\')
            {
                if (!char.IsSurrogate(character))
                {
                    literal[length++] = character;
                    index++;

                    continue;
                }
                if (!IsLoneSurrogate(value, index))
                {
                    literal[length++] = character;
                    literal[length++] = value[index + 1];
                    index += 2;

                    continue;
                }
            }

            index++;

            var neededLength = length + 6 + value.Length - index + 1;

            if (literal.Length < neededLength)
            {
                Array.Resize(ref literal, Math.Max(neededLength, literal.Length * 3 / 2));
            }

            var escape = character switch
            {
                '"' or '\\' => character,
                '\b' => 'b',
                '\f' => 'f',
                '\n' => 'n',
                '\r' => 'r',
                '\t' => 't',
                _ => 'u',
            };

            literal[length++] = '\\';
            literal[length++] = escape;

            if (escape == 'u')
            {
                var code = (int)character;
                literal[length++] = HexDigits[(code >> 12) & 0xf];
                literal[length++] = HexDigits[(code >> 8) & 0xf];
                literal[length++] = HexDigits[(code >> 4) & 0xf];
                literal[length++] = HexDigits[code & 0xf];
            }
        }

        literal[length++] = '"';

        return new string(literal, 0, length);
    }

    /// <summary>
    /// Finds the next quote, backslash, control character or unpaired surrogate, or returns the
    /// length.
    /// </summary>
    internal static int FindSpecialCharacter(string value, int index)
    {
#if NET8_0_OR_GREATER
        if (Vector128.IsHardwareAccelerated && value.Length - index >= Vector128<ushort>.Count)
        {
            var units = MemoryMarshal.Cast<char, ushort>(value.AsSpan());
            var space = Vector128.Create((ushort)' ');
            var quote = Vector128.Create((ushort)'"');
            var backslash = Vector128.Create((ushort)'\\');
            var surrogateMask = Vector128.Create((ushort)0xF800);
            var surrogateTag = Vector128.Create((ushort)0xD800);
            var vectorLimit = units.Length - Vector128<ushort>.Count;

            while (index <= vectorLimit)
            {
                var chunk = Vector128.Create(units.Slice(index, Vector128<ushort>.Count));
                var hit =
                    Vector128.LessThan(chunk, space)
                    | Vector128.Equals(chunk, quote)
                    | Vector128.Equals(chunk, backslash)
                    | Vector128.Equals(chunk & surrogateMask, surrogateTag);

                if (hit == Vector128<ushort>.Zero)
                {
                    index += Vector128<ushort>.Count;
                    continue;
                }

                // Fall through to scalar loop for this 8-char block (and handle valid surrogate pairs).
                var blockEnd = index + Vector128<ushort>.Count;
                for (; index < blockEnd; index++)
                {
                    var character = value[index];
                    if (character < ' ' || character == '"' || character == '\\')
                    {
                        return index;
                    }
                    if (char.IsSurrogate(character))
                    {
                        if (IsLoneSurrogate(value, index))
                        {
                            return index;
                        }
                        index++;
                    }
                }
            }
        }
#endif
        for (; index < value.Length; index++)
        {
            var character = value[index];

            if (character < ' ' || character == '"' || character == '\\')
            {
                break;
            }
            if (char.IsSurrogate(character))
            {
                if (IsLoneSurrogate(value, index))
                {
                    break;
                }
                index++;
            }
        }

        return index;
    }

    private static bool IsLoneSurrogate(string value, int index)
    {
        var character = value[index];

        if (char.IsHighSurrogate(character))
        {
            return index + 1 >= value.Length || !char.IsLowSurrogate(value[index + 1]);
        }

        return char.IsLowSurrogate(character);
    }

    private void WriteStringLiteralBytes(string value, bool appendColon)
    {
        var suffixLength = appendColon ? 2 : 1;

        if (value.Length <= ShortStringThreshold)
        {
            Reserve(value.Length + 1 + suffixLength);
            buffer[offset++] = (byte)'"';
            for (var index = 0; index < value.Length; index++)
            {
                var character = value[index];
                if (character >= ' ' && character < 0x80 && character != '"' && character != '\\')
                {
                    buffer[offset++] = (byte)character;
                }
                else
                {
                    WriteEscapedRemainder(value, index, appendColon);
                    return;
                }
            }
            buffer[offset++] = (byte)'"';
            if (appendColon)
            {
                buffer[offset++] = (byte)':';
            }
            return;
        }

        var special = FindSpecialCharacter(value, 0);
        if (special == value.Length)
        {
            var byteCount = Utf8.GetByteCount(value);
            Reserve(checked(byteCount + 1 + suffixLength));
            buffer[offset++] = (byte)'"';
            offset += Utf8.GetBytes(value, 0, value.Length, buffer, offset);
            buffer[offset++] = (byte)'"';
            if (appendColon)
            {
                buffer[offset++] = (byte)':';
            }
            return;
        }

        Reserve(checked(value.Length + 16));
        buffer[offset++] = (byte)'"';
        if (special > 0)
        {
            WriteUtf8Slice(value, 0, special);
        }
        WriteEscapedRemainder(value, special, appendColon);
    }

    private void WriteEscapedRemainder(string value, int index, bool appendColon)
    {
        while (index < value.Length)
        {
            var next = FindSpecialCharacter(value, index);
            if (next > index)
            {
                WriteUtf8Slice(value, index, next - index);
                index = next;
                if (index >= value.Length)
                {
                    break;
                }
            }

            var character = value[index++];
            var escape = character switch
            {
                '"' or '\\' => (byte)character,
                '\b' => (byte)'b',
                '\f' => (byte)'f',
                '\n' => (byte)'n',
                '\r' => (byte)'r',
                '\t' => (byte)'t',
                _ => (byte)'u',
            };

            if (escape == (byte)'u')
            {
                Reserve(6);
                buffer[offset++] = (byte)'\\';
                buffer[offset++] = (byte)'u';
                var code = (int)character;
                buffer[offset++] = (byte)HexDigits[(code >> 12) & 0xf];
                buffer[offset++] = (byte)HexDigits[(code >> 8) & 0xf];
                buffer[offset++] = (byte)HexDigits[(code >> 4) & 0xf];
                buffer[offset++] = (byte)HexDigits[code & 0xf];
            }
            else
            {
                Reserve(2);
                buffer[offset++] = (byte)'\\';
                buffer[offset++] = escape;
            }
        }

        if (appendColon)
        {
            Reserve(2);
            buffer[offset++] = (byte)'"';
            buffer[offset++] = (byte)':';
        }
        else
        {
            WriteAsciiByte((byte)'"');
        }
    }

    private void WriteUtf8Slice(string value, int start, int count)
    {
        var slice = value.AsSpan(start, count);
        var byteCount = Utf8.GetByteCount(slice);
        Reserve(byteCount);
        offset += Utf8.GetBytes(slice, buffer.AsSpan(offset, byteCount));
    }

    private void WriteAsciiSpan(ReadOnlySpan<char> chars)
    {
        Reserve(chars.Length);
        for (var index = 0; index < chars.Length; index++)
        {
            buffer[offset++] = (byte)chars[index];
        }
    }

    private void WriteAsciiString(string text)
    {
        Reserve(text.Length);
        for (var index = 0; index < text.Length; index++)
        {
            buffer[offset++] = (byte)text[index];
        }
    }

    private void WriteAsciiByte(byte value)
    {
        Reserve(1);
        buffer[offset++] = value;
    }

    private void Reserve(int length)
    {
        var end = checked(offset + length);
        if (end <= buffer.Length)
        {
            return;
        }

        var capacity = buffer.Length;
        if (end > capacity * 2L)
        {
            capacity = end;
        }
        else
        {
            while (capacity < end)
            {
                capacity = capacity > int.MaxValue / 2 ? end : capacity * 2;
            }
        }
        Array.Resize(ref buffer, capacity);
    }

    private void PushContainer()
    {
        if (depth < 64)
        {
            commaBits &= ~(1UL << depth);
        }
        else
        {
            extraCommas ??= new List<bool>();
            extraCommas.Add(false);
        }
        depth++;
    }

    private void PopContainer()
    {
        depth--;
        if (depth >= 64)
        {
            extraCommas!.RemoveAt(extraCommas.Count - 1);
        }
    }

    private void BeginValue()
    {
        if (hasKey)
        {
            hasKey = false;

            return;
        }

        if (depth == 0)
        {
            return;
        }

        var last = depth - 1;

        if (last < 64)
        {
            var bit = 1UL << last;
            if ((commaBits & bit) != 0)
            {
                WriteAsciiByte((byte)',');
            }
            else
            {
                commaBits |= bit;
            }
        }
        else
        {
            var extraIndex = last - 64;
            if (extraCommas![extraIndex])
            {
                WriteAsciiByte((byte)',');
            }
            else
            {
                extraCommas[extraIndex] = true;
            }
        }
    }
}
