#nullable enable
using System.Collections.Generic;
using System.Text;
using System.Text.RegularExpressions;
using Typeport.Typecast.Json.Write;

namespace Typeport.Typecast.Json.Read;

internal sealed class JsonPath
{
    private static readonly Regex PlainKey = new(@"^[\p{L}\p{N}_-]+$");

    private readonly List<(string? Key, int Index)> segments = new();

    public void PushKey(string key) => segments.Add((key, 0));

    public void PushIndex(int index) => segments.Add((null, index));

    public void SetIndex(int index) => segments[segments.Count - 1] = (null, index);

    public void Pop() => segments.RemoveAt(segments.Count - 1);

    public override string ToString()
    {
        var text = new StringBuilder();

        for (var position = 0; position < segments.Count; position++)
        {
            var (key, index) = segments[position];

            if (key == null)
            {
                text.Append('[').Append(index).Append(']');
            }
            else if (!PlainKey.IsMatch(key))
            {
                text.Append('[').Append(JsonWriter.FormatStringLiteral(key)).Append(']');
            }
            else
            {
                text.Append(position == 0 ? key : $".{key}");
            }
        }

        return text.ToString();
    }
}
