#nullable enable
using Typeport.Duplex.Internal.Frames;

namespace Typeport.Duplex.Integration;

public readonly ref struct InboundSlice
{
    private readonly byte[] batch;
    private readonly Slice slice;

    internal InboundSlice(byte[] batch, Slice slice, uint connection, byte core)
    {
        this.batch = batch;
        this.slice = slice;
        Connection = connection;
        Core = core;
    }

    public FrameReader CreateReader() => new(batch, slice.Start, slice.End);

    public uint Connection { get; }

    public byte Core { get; }
}
