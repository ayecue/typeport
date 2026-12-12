#nullable enable

namespace Typeport.Typecast.Json.Read;

public struct JsonArrayScope
{
    internal JsonArrayScope(bool isComplete)
    {
        IsComplete = isComplete;
        Count = 0;
    }

    internal bool IsComplete { get; set; }

    public int Count { get; internal set; }
}
