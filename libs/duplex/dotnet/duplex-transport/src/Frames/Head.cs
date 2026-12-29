#nullable enable
using System;

namespace Typeport.Duplex.Integration;

public readonly struct FrameHead
{
    /// <summary>The runtime's limit for a byte array. <c>netstandard2.1</c> has no <c>Array.MaxLength</c>.</summary>
    private const int MaxArrayLength = 0x7fffffc7;

    public FrameHead(FrameKind kind, long length, uint? id)
    {
        Kind = kind;
        Length = length;
        Id = id;
    }

    public FrameKind Kind { get; }

    public long Length { get; }

    public uint? Id { get; }

    public int GetBufferLimit() => (int)Math.Min(Length, MaxArrayLength);
}
