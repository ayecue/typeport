#nullable enable
using Typeport.Typecast.Json.Errors;

namespace Typeport.Typecast.Json.Read;

/// <summary>Syntax errors from <see cref="FindSyntaxError"/> take precedence over value errors.</summary>
internal sealed class JsonCursor
{
    private const int MaxDepth = 256;

    private int depth;

    public JsonCursor(string text)
    {
        Text = text;
    }

    public string Text { get; }

    public int Index { get; set; }

    public char Current => Index < Text.Length ? Text[Index] : '\0';

    public bool IsAtEnd => Index >= Text.Length;

    public static JsonDecodeException? FindSyntaxError(string text)
    {
        var cursor = new JsonCursor(text);

        try
        {
            cursor.SkipWhitespace();
            cursor.SkipValue();
            cursor.VerifyEnd();

            return null;
        }
        catch (JsonDecodeException exception)
        {
            return exception;
        }
    }

    public void VerifyEnd()
    {
        var end = Index;

        while (end < Text.Length && Text[end] is ' ' or '\t' or '\r' or '\n')
        {
            end++;
        }

        if (end < Text.Length)
        {
            throw FailAt(end, "the document continues after its value");
        }
    }

    public void SkipValue()
    {
        switch (Current)
        {
            case '{':
                SkipObject();

                break;
            case '[':
                SkipArray();

                break;
            case '"':
                SkipString();

                break;
            case 't':
                SkipKeyword("true");

                break;
            case 'f':
                SkipKeyword("false");

                break;
            case 'n':
                SkipKeyword("null");

                break;
            case '-' or (>= '0' and <= '9'):
                SkipNumber();

                break;
            default:
                throw FailValueStart();
        }
    }

    public bool IsValueStart() =>
        !IsAtEnd && Current is '{' or '[' or '"' or 't' or 'f' or 'n' or '-' or (>= '0' and <= '9');

    public JsonDecodeException FailValueStart() =>
        IsAtEnd ? Fail("the input ends before a value") : Fail("expected a value");

    public void BeginKey()
    {
        if (Current != '"')
        {
            throw Fail("expected a key");
        }
    }

    public void ExpectColon()
    {
        SkipWhitespace();

        if (Current != ':')
        {
            throw Fail("expected `:` after a key");
        }

        Index++;
        SkipWhitespace();
    }

    /// <summary>Returns whether it consumed <paramref name="close"/> rather than <c>,</c>.</summary>
    public bool EndEntry(char close, string message)
    {
        SkipWhitespace();

        if (Current == ',')
        {
            Index++;
            SkipWhitespace();

            return false;
        }

        if (Current != close)
        {
            throw Fail(message);
        }

        Exit();

        return true;
    }

    public void Enter()
    {
        if (depth == MaxDepth)
        {
            throw Fail($"value nesting exceeds {MaxDepth} levels");
        }

        depth++;
        Index++;
        SkipWhitespace();
    }

    public void Exit()
    {
        Index++;
        depth--;
    }

    /// <summary>Returns whether the string contains escapes.</summary>
    public bool SkipString()
    {
        var hasEscape = false;

        Index++;

        while (true)
        {
            if (IsAtEnd)
            {
                throw Fail("an unterminated string");
            }

            var character = Text[Index];

            if (character == '"')
            {
                Index++;

                return hasEscape;
            }

            if (character < ' ')
            {
                throw Fail("a string contains an unescaped control character");
            }

            if (character == '\\')
            {
                hasEscape = true;
                Index++;
                SkipEscape();
            }
            else if (char.IsHighSurrogate(character))
            {
                if (Index + 1 >= Text.Length || !char.IsLowSurrogate(Text[Index + 1]))
                {
                    throw Fail("an unpaired surrogate");
                }

                Index += 2;
            }
            else if (char.IsLowSurrogate(character))
            {
                throw Fail("an unpaired surrogate");
            }
            else
            {
                Index++;
            }
        }
    }

    private void SkipEscape()
    {
        switch (Current)
        {
            case '"' or '\\' or '/' or 'b' or 'f' or 'n' or 'r' or 't':
                Index++;

                break;
            case 'u':
                Index++;
                SkipUnicodeEscape();

                break;
            default:
                throw Fail("an invalid escape");
        }
    }

    private void SkipUnicodeEscape()
    {
        var high = (char)ParseHex();

        if (char.IsLowSurrogate(high))
        {
            throw Fail("an unpaired surrogate");
        }

        if (!char.IsHighSurrogate(high))
        {
            return;
        }

        if (string.CompareOrdinal(Text, Index, "\\u", 0, 2) != 0)
        {
            throw Fail("an unpaired surrogate");
        }

        Index += 2;

        if (!char.IsLowSurrogate((char)ParseHex()))
        {
            throw Fail("an unpaired surrogate");
        }
    }

    private int ParseHex()
    {
        if (Index + 4 > Text.Length)
        {
            throw Fail("expected four hex digits");
        }

        var value = 0;

        for (var position = Index; position < Index + 4; position++)
        {
            var digit = Text[position] switch
            {
                >= '0' and <= '9' and var character => character - '0',
                >= 'a' and <= 'f' and var character => character - 'a' + 10,
                >= 'A' and <= 'F' and var character => character - 'A' + 10,
                _ => -1,
            };

            if (digit < 0)
            {
                throw Fail("expected four hex digits");
            }

            value = (value << 4) | digit;
        }

        Index += 4;

        return value;
    }

    public void SkipNumber()
    {
        if (Current == '-')
        {
            Index++;
        }

        if (Current == '0')
        {
            Index++;
        }
        else if (Current is >= '1' and <= '9')
        {
            SkipDigits();
        }
        else
        {
            throw Fail("expected a digit");
        }

        if (Current == '.')
        {
            Index++;
            RequireDigits();
        }

        if (Current is 'e' or 'E')
        {
            Index++;

            if (Current is '+' or '-')
            {
                Index++;
            }

            RequireDigits();
        }
    }

    private void RequireDigits()
    {
        if (Current is < '0' or > '9')
        {
            throw Fail("expected a digit");
        }

        SkipDigits();
    }

    private void SkipDigits()
    {
        while (Current is >= '0' and <= '9')
        {
            Index++;
        }
    }

    public void SkipKeyword(string keyword)
    {
        if (string.CompareOrdinal(Text, Index, keyword, 0, keyword.Length) != 0)
        {
            throw Fail("expected a value");
        }

        Index += keyword.Length;
    }

    public void SkipWhitespace()
    {
        while (Index < Text.Length && Text[Index] is ' ' or '\t' or '\r' or '\n')
        {
            Index++;
        }
    }

    /// <summary>Both 1-based; the column counts code points.</summary>
    public JsonLocation Locate(string path, int index)
    {
        var line = 1;
        var lineStart = 0;

        for (var position = 0; position < index; position++)
        {
            if (Text[position] == '\n')
            {
                line++;
                lineStart = position + 1;
            }
        }

        var column = 1;

        for (var position = lineStart; position < index; position++)
        {
            if (!char.IsLowSurrogate(Text[position]))
            {
                column++;
            }
        }

        return new JsonLocation(path, line, column);
    }

    private JsonDecodeException Fail(string failure) =>
        FailAt(System.Math.Min(Index, Text.Length), failure);

    private JsonDecodeException FailAt(int index, string failure) =>
        new(failure, Locate("", index));

    private void SkipObject()
    {
        Enter();

        if (Current == '}')
        {
            Exit();

            return;
        }

        do
        {
            BeginKey();
            SkipString();
            ExpectColon();
            SkipValue();
        } while (!EndEntry('}', "expected `,` or `}`"));
    }

    private void SkipArray()
    {
        Enter();

        if (Current == ']')
        {
            Exit();

            return;
        }

        do
        {
            SkipValue();
        } while (!EndEntry(']', "expected `,` or `]`"));
    }
}
