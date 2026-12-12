#nullable enable
namespace Typeport.Typecast.Json.Read;

public struct JsonObjectScope
{
    internal JsonObjectScope(int offset, bool isComplete)
    {
        Offset = offset;
        IsComplete = isComplete;
        Count = 0;
    }

    public int Offset { get; }

    public int Count { get; internal set; }

    internal bool IsComplete { get; set; }
}
