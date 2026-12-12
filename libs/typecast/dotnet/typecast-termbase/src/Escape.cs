#nullable enable
using System.Text;

namespace Typeport.Typecast.Termbase;

/// <summary>
/// The escaping of a string's text, as the Rust <c>Escape</c> writes it: line feed, carriage return, BEL, ESC and
/// <c>~</c> are <c>~n</c>, <c>~r</c>, <c>~a</c>, <c>~e</c> and <c>~t</c>, so a printed line carries the complete text.
/// </summary>
public static class Escape
{
    public const char Character = '~';

    private const string Letters = "nraet";

    /// <summary>The characters the escapes stand for, each at the index of its letter in <see cref="Letters"/>.</summary>
    private static readonly char[] Table = { '\n', '\r', '\u0007', '\u001b', Character };

    public static void Write(string text, StringBuilder buffer)
    {
        if (text.IndexOfAny(Table) < 0)
        {
            buffer.Append(text);
            return;
        }
        foreach (var character in text)
        {
            var index = System.Array.IndexOf(Table, character);
            if (index < 0)
            {
                buffer.Append(character);
            }
            else
            {
                buffer.Append(Character).Append(Letters[index]);
            }
        }
    }

    /// <summary>
    /// Null for a text with an unknown escape, which <paramref name="unknown"/> contains, or ending inside an escape,
    /// where <paramref name="unknown"/> is null.
    /// </summary>
    public static string? Read(string text, out string? unknown)
    {
        unknown = null;
        if (text.IndexOf(Character) < 0)
        {
            return text;
        }
        var result = new StringBuilder(text.Length);
        for (var position = 0; position < text.Length; position++)
        {
            var character = text[position];
            if (character != Character)
            {
                result.Append(character);
                continue;
            }
            position++;
            if (position >= text.Length)
            {
                return null;
            }
            var index = Letters.IndexOf(text[position]);
            if (index < 0)
            {
                var isPair =
                    char.IsHighSurrogate(text[position])
                    && position + 1 < text.Length
                    && char.IsLowSurrogate(text[position + 1]);
                unknown = text.Substring(position - 1, isPair ? 3 : 2);
                return null;
            }
            result.Append(Table[index]);
        }
        return result.ToString();
    }
}
