#nullable enable
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Integration;

public sealed class Frame
{
    public Frame(FrameKind kind)
    {
        Kind = kind;
    }

    public FrameKind Kind { get; }

    public uint TypeId { get; set; }

    public uint? Id { get; set; }

    public BinaryReader? Body { get; set; }

    public ErrorCode? Code { get; set; }

    // A local limit can reject a Failure before its peer-supplied code is decoded.
    public bool IsPeerRejection { get; set; }

    public Violation? Violation { get; set; }

    public uint Count { get; set; }

    public bool Ends { get; set; }

    public Control? Control { get; set; }
}
