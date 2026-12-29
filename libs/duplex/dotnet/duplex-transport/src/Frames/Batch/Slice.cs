#nullable enable
namespace Typeport.Duplex.Internal.Frames;

internal readonly struct Slice
{
    public Slice(SliceKey key, int start, int end)
    {
        Key = key;
        Start = start;
        End = end;
    }

    public SliceKey Key { get; }

    public int Start { get; }

    public int End { get; }
}
