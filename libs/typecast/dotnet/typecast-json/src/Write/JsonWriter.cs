#nullable enable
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
        var literal = new StringBuilder(value.Length + 2).Append('"');

        for (var index = 0; index < value.Length; index++)
        {
            var character = value[index];

            switch (character)
            {
                case '"':
                    literal.Append("\\\"");

                    break;
                case '\\':
                    literal.Append("\\\\");

                    break;
                case '\b':
                    literal.Append("\\b");

                    break;
                case '\f':
                    literal.Append("\\f");

                    break;
                case '\n':
                    literal.Append("\\n");

                    break;
                case '\r':
                    literal.Append("\\r");

                    break;
                case '\t':
                    literal.Append("\\t");

                    break;
                case < ' ':
                    literal
                        .Append("\\u")
                        .Append(((int)character).ToString("x4", CultureInfo.InvariantCulture));

                    break;
                default:
                    if (IsLoneSurrogate(value, index))
                    {
                        literal
                            .Append("\\u")
                            .Append(((int)character).ToString("x4", CultureInfo.InvariantCulture));
                    }
                    else
                    {
                        literal.Append(character);
                        if (char.IsHighSurrogate(character))
                        {
                            literal.Append(value[++index]);
                        }
                    }

                    break;
            }
        }

        return literal.Append('"').ToString();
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
