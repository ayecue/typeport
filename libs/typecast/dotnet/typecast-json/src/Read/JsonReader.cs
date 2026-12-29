#nullable enable
using System;
using System.Buffers;
using System.Collections.Generic;
using System.Text;
using Typeport.Typecast.Json.Errors;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Typecast.Json.Read;

/// <summary>
/// Reads in one pass, validating each token read or skipped; a syntax error of the document takes precedence over a
/// value error.
/// </summary>
public sealed class JsonReader
{
    public const ushort NewestMinor = ushort.MaxValue;

    private static readonly UTF8Encoding Utf8 = new(false, true);

    private readonly JsonCursor cursor;
    private readonly JsonDecodeException? encodingFailure;
    private readonly JsonPath path = new();
    private int valueStart;
    private int keyStart;

    private JsonReader(
        string text,
        JsonDecodeException? encodingFailure,
        ushort minor,
        bool validates,
        bool rejectsUnknownFields
    )
    {
        cursor = new JsonCursor(text);
        this.encodingFailure = encodingFailure;
        Minor = minor;
        Validates = validates;
        RejectsUnknownFields = rejectsUnknownFields;
    }

    public ushort Minor { get; }

    public bool Validates { get; }

    /// <summary>Unknown object entries are otherwise skipped as fields of a newer minor.</summary>
    public bool RejectsUnknownFields { get; }

    public static JsonReader Parse(
        string text,
        ushort minor = NewestMinor,
        bool validates = false,
        bool rejectsUnknownFields = false
    ) => new(text, null, minor, validates, rejectsUnknownFields);

    /// <summary>Input that is not UTF-8 fails the first read, not this call.</summary>
    public static JsonReader Parse(
        byte[] bytes,
        ushort minor = NewestMinor,
        bool validates = false,
        bool rejectsUnknownFields = false
    )
    {
        try
        {
            return new JsonReader(
                Utf8.GetString(bytes),
                null,
                minor,
                validates,
                rejectsUnknownFields
            );
        }
        catch (DecoderFallbackException)
        {
            var failure = new JsonDecodeException(
                "the input isn't UTF-8",
                new JsonLocation("", 1, 1)
            );

            return new JsonReader("", failure, minor, validates, rejectsUnknownFields);
        }
    }

    public T ReadDocument<T>(Func<JsonReader, T> read)
    {
        var value = read(this);

        VerifyEnd();

        return value;
    }

    public void VerifyEnd()
    {
        if (encodingFailure != null)
        {
            throw encodingFailure;
        }

        cursor.VerifyEnd();
    }

    public int BeginValue()
    {
        if (encodingFailure != null)
        {
            throw encodingFailure;
        }

        cursor.SkipWhitespace();
        valueStart = cursor.Index;

        if (!cursor.IsValueStart())
        {
            throw cursor.FailValueStart();
        }

        return valueStart;
    }

    public bool IsNull()
    {
        BeginValue();

        return cursor.Current == 'n';
    }

    public void ReadNull()
    {
        BeginValue();
        RequireStart('n', "null");
        cursor.SkipKeyword("null");
    }

    public bool ReadBool()
    {
        BeginValue();

        switch (cursor.Current)
        {
            case 't':
                cursor.SkipKeyword("true");

                return true;
            case 'f':
                cursor.SkipKeyword("false");

                return false;
            default:
                throw FailType("a boolean");
        }
    }

    public string ReadString()
    {
        BeginValue();
        RequireStart('"', "a string");

        return ReadStringToken();
    }

    internal ReadOnlySpan<char> ReadStringSpan()
    {
        BeginValue();
        RequireStart('"', "a string");

        var start = cursor.Index;
        var hasEscape = cursor.SkipString();
        var text = cursor.Text;

        if (!hasEscape)
        {
            return text.AsSpan(start + 1, cursor.Index - start - 2);
        }

        return DecodeEscapedString(start, text).AsSpan();
    }

    /// <summary>Returns the number's unconverted JSON text.</summary>
    public string ReadNumber()
    {
        BeginValue();

        if (cursor.Current is not ('-' or (>= '0' and <= '9')))
        {
            throw FailType("a number");
        }

        var start = cursor.Index;

        cursor.SkipNumber();

        return cursor.Text.Substring(start, cursor.Index - start);
    }

    internal ReadOnlySpan<char> ReadNumberSpan()
    {
        BeginValue();

        if (cursor.Current is not ('-' or (>= '0' and <= '9')))
        {
            throw FailType("a number");
        }

        var start = cursor.Index;

        cursor.SkipNumber();

        return cursor.Text.AsSpan(start, cursor.Index - start);
    }

    public JsonArrayScope BeginArray()
    {
        BeginValue();
        RequireStart('[', "an array");
        cursor.Enter();

        if (cursor.Current == ']')
        {
            cursor.Exit();

            return new JsonArrayScope(true);
        }

        path.PushIndex(0);

        return new JsonArrayScope(false);
    }

    public bool ReadNextItem(ref JsonArrayScope scope)
    {
        if (scope.IsComplete)
        {
            return false;
        }

        if (scope.Count > 0 && cursor.EndEntry(']', "expected `,` or `]`"))
        {
            path.Pop();
            scope.IsComplete = true;

            return false;
        }

        path.SetIndex(scope.Count);
        scope.Count++;

        return true;
    }

    public JsonObjectScope BeginObject()
    {
        BeginValue();
        RequireStart('{', "an object");
        cursor.Enter();

        if (cursor.Current == '}')
        {
            cursor.Exit();

            return new JsonObjectScope(valueStart, true);
        }

        return new JsonObjectScope(valueStart, false);
    }

    /// <summary>
    /// The caller skips an unread entry with <see cref="Skip"/>; a repeated key replaces the earlier entry, as in
    /// <c>JSON.parse</c>.
    /// </summary>
    public bool ReadNextKey(ref JsonObjectScope scope, out string key)
    {
        key = "";

        if (scope.IsComplete)
        {
            return false;
        }

        if (scope.Count > 0)
        {
            path.Pop();

            if (cursor.EndEntry('}', "expected `,` or `}`"))
            {
                scope.IsComplete = true;

                return false;
            }
        }

        cursor.BeginKey();
        keyStart = cursor.Index;
        key = ReadStringToken();
        cursor.ExpectColon();
        path.PushKey(key);
        scope.Count++;

        return true;
    }

    public void SkipObject()
    {
        var scope = BeginObject();

        while (ReadNextKey(ref scope, out _))
        {
            Skip();
        }
    }

    public void Skip()
    {
        BeginValue();
        cursor.SkipValue();
    }

    public JsonDecodeException Fail(string failure) => FailAt(valueStart, failure);

    public JsonDecodeException FailAt(int offset, string failure) =>
        FindSyntaxError() ?? new JsonDecodeException(failure, Locate(offset));

    public JsonDecodeException FailKey(string failure) => FailAt(keyStart, failure);

    public JsonDecodeException FailMissingField(int offset, string key) =>
        FailAt(offset, $"the field `{key}` is missing");

    public JsonDecodeException FailUnknownField(string key, string name) =>
        FailKey($"`{key}` isn't a field of `{name}`");

    public JsonDecodeException FailUnknownVariant(string key, string union)
    {
        BeginValue();

        return Fail($"`{key}` isn't a variant of `{union}`");
    }

    public JsonDecodeException FailVariantCount(int offset) =>
        FailAt(
            offset,
            "a union value is an object with exactly one entry, named after its variant"
        );

    public int GetKeyOffset() => keyStart;

    public Exception CreateValidationException(int offset, Requirement requirement) =>
        (Exception?)FindSyntaxError()
        ?? new JsonValidationException(
            requirement,
            Locate(offset),
            ValidationException.DescribeRequirement(requirement)
        );

    public Exception CreateValidationException(int offset, Requirement requirement, object bound) =>
        (Exception?)FindSyntaxError()
        ?? new JsonValidationException(
            requirement,
            Locate(offset),
            ValidationException.DescribeBound(requirement, bound)
        );

    private JsonDecodeException? FindSyntaxError() =>
        encodingFailure ?? JsonCursor.FindSyntaxError(cursor.Text);

    private JsonLocation Locate(int offset) => cursor.Locate(path.ToString(), offset);

    private void RequireStart(char start, string target)
    {
        if (cursor.Current != start)
        {
            throw FailType(target);
        }
    }

    private JsonDecodeException FailType(string target)
    {
        var actual = cursor.Current switch
        {
            'n' => "null",
            't' or 'f' => "a boolean",
            '"' => "a string",
            '[' => "an array",
            '{' => "an object",
            _ => "a number",
        };

        return Fail($"expected {target}, not {actual}");
    }

    private string ReadStringToken()
    {
        var start = cursor.Index;
        var hasEscape = cursor.SkipString();
        var text = cursor.Text;

        if (!hasEscape)
        {
            return text.Substring(start + 1, cursor.Index - start - 2);
        }

        return DecodeEscapedString(start, text);
    }

    private string DecodeEscapedString(int start, string text)
    {
        var maxLength = cursor.Index - start - 2;
        char[]? rented = null;
        Span<char> destination =
            maxLength <= 256
                ? stackalloc char[256]
                : (rented = ArrayPool<char>.Shared.Rent(maxLength));

        try
        {
            var written = 0;
            var end = cursor.Index - 1;
            var index = start + 1;

            while (index < end)
            {
                var escape = text.IndexOf('\\', index, end - index);
                var runEnd = escape < 0 ? end : escape;
                var runLength = runEnd - index;

                if (runLength > 0)
                {
                    text.AsSpan(index, runLength).CopyTo(destination.Slice(written));
                    written += runLength;
                }

                index = runEnd;

                if (escape >= 0)
                {
                    index += AppendEscape(destination, ref written, text, escape);
                }
            }

            return new string(destination.Slice(0, written));
        }
        finally
        {
            if (rented != null)
            {
                ArrayPool<char>.Shared.Return(rented);
            }
        }
    }

    /// <summary>Requires an escape already validated by the cursor.</summary>
    private static int AppendEscape(Span<char> destination, ref int written, string text, int index)
    {
        switch (text[index + 1])
        {
            case 'b':
                destination[written++] = '\b';

                return 2;
            case 'f':
                destination[written++] = '\f';

                return 2;
            case 'n':
                destination[written++] = '\n';

                return 2;
            case 'r':
                destination[written++] = '\r';

                return 2;
            case 't':
                destination[written++] = '\t';

                return 2;
            case 'u':
                var high = ParseHex4(text, index + 2);

                destination[written++] = high;

                if (!char.IsHighSurrogate(high))
                {
                    return 6;
                }

                destination[written++] = ParseHex4(text, index + 8);

                return 12;
            default:
                destination[written++] = text[index + 1];

                return 2;
        }
    }

    private static char ParseHex4(string text, int start)
    {
        var value = 0;
        for (var position = start; position < start + 4; position++)
        {
            var ch = text[position];
            var digit =
                ch <= '9' ? ch - '0'
                : ch <= 'F' ? ch - 'A' + 10
                : ch - 'a' + 10;
            value = (value << 4) | digit;
        }
        return (char)value;
    }
}
