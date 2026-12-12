#nullable enable
using System.Text;
using Typeport.Typecast.Json.Read;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Typecast.Json.Values;

/// <summary>A key's length counts its UTF-8 bytes.</summary>
public sealed class JsonStringKeyCodec : IJsonKeyCodec<string>
{
    private static readonly UTF8Encoding Utf8 = new(false, false);

    private readonly long min;
    private readonly long max;
    private readonly Pattern? pattern;

    public JsonStringKeyCodec(long min = 0, long max = long.MaxValue, Pattern? pattern = null)
    {
        this.min = min;
        this.max = max;
        this.pattern = pattern;
    }

    public string GetText(string key) => key;

    public string ReadKey(JsonReader reader, string text)
    {
        if (!reader.Validates)
        {
            return text;
        }

        var bytes = Utf8.GetBytes(text);
        var offset = reader.GetKeyOffset();

        if (bytes.Length < min)
        {
            throw reader.CreateValidationException(offset, Requirement.MinLength, min);
        }

        if (bytes.Length > max)
        {
            throw reader.CreateValidationException(offset, Requirement.MaxLength, max);
        }

        if (pattern != null && !pattern.Matches(bytes, 0, bytes.Length))
        {
            throw reader.CreateValidationException(offset, Requirement.Pattern);
        }

        return text;
    }
}
