#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using Typeport.Typecast.Core.Imports;
using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;

namespace Typeport.Typecast.Json.Write;

/// <summary>Writes no whitespace and no raw newline.</summary>
public sealed class JsonWriter
{
    private readonly StringBuilder text = new();

    /// <summary>Per open container: whether the next element needs a comma.</summary>
    private readonly List<bool> commas = new();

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
        text.Append('{');
        commas.Add(false);
    }

    public void EndObject()
    {
        commas.RemoveAt(commas.Count - 1);
        text.Append('}');
    }

    public void BeginArray()
    {
        BeginValue();
        text.Append('[');
        commas.Add(false);
    }

    public void EndArray()
    {
        commas.RemoveAt(commas.Count - 1);
        text.Append(']');
    }

    public void WriteKey(string key)
    {
        BeginValue();
        text.Append(FormatStringLiteral(key)).Append(':');
        hasKey = true;
    }

    public void WriteNull() => WriteToken("null");

    public void WriteBool(bool value) => WriteToken(value ? "true" : "false");

    public void WriteString(string value) => WriteToken(FormatStringLiteral(value));

    public void WriteInteger(long value) =>
        WriteToken(value.ToString(CultureInfo.InvariantCulture));

    public void WriteDouble(double value)
    {
        if (double.IsNaN(value) || double.IsInfinity(value))
        {
            throw new JsonEncodeException(JsonEncodeFailure.NonFinite);
        }

        WriteToken(value.ToString("R", CultureInfo.InvariantCulture));
    }

    public void WriteSingle(float value)
    {
        if (float.IsNaN(value) || float.IsInfinity(value))
        {
            throw new JsonEncodeException(JsonEncodeFailure.NonFinite);
        }

        WriteToken(value.ToString("R", CultureInfo.InvariantCulture));
    }

    public string GetText() => text.ToString();

    public byte[] ToBytes() => Encoding.UTF8.GetBytes(text.ToString());

    public void Clear()
    {
        text.Clear();
        commas.Clear();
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
                ((int)character)
                    .ToString("x4", CultureInfo.InvariantCulture)
                    .CopyTo(0, literal, length, 4);
                length += 4;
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

    private void WriteToken(string token)
    {
        BeginValue();
        text.Append(token);
    }

    private void BeginValue()
    {
        if (hasKey)
        {
            hasKey = false;

            return;
        }

        var last = commas.Count - 1;

        if (last < 0)
        {
            return;
        }

        if (commas[last])
        {
            text.Append(',');
        }

        commas[last] = true;
    }
}
