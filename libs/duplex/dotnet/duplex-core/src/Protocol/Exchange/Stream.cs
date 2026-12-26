#nullable enable
using System;

namespace Typeport.Duplex;

public sealed class StreamType
{
    public StreamType(
        PayloadType? start,
        PayloadType item,
        PayloadType? end,
        uint minItems,
        uint? maxItems,
        uint? itemSize
    )
    {
        Start = start;
        Item = item ?? throw new ArgumentNullException(nameof(item));
        End = end;
        MinItems = minItems;
        MaxItems = maxItems;
        ItemSize = itemSize;
    }

    public PayloadType? Start { get; }

    public PayloadType Item { get; }

    public PayloadType? End { get; }

    public uint MinItems { get; }

    public uint? MaxItems { get; }

    public uint? ItemSize { get; }
}
