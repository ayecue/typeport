#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Integration;

public sealed class Control
{
    public Control(FrameKind kind)
    {
        Kind = kind;
    }

    public FrameKind Kind { get; }

    public uint Id { get; set; }

    public uint Connection { get; set; }

    public VersionNumber Core { get; set; }

    public VersionNumber Protocol { get; set; }

    public uint Fingerprint { get; set; }

    public string? Deprecation { get; set; }

    public ErrorCode Reason { get; set; }

    public IReadOnlyList<ushort> Majors { get; set; } = Array.Empty<ushort>();

    public byte[] Payload { get; set; } = Array.Empty<byte>();
}
