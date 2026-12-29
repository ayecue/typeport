#nullable enable
using System;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Integration;

internal readonly struct PendingStreamItem
{
    public PendingStreamItem(byte kind, uint id, int length)
    {
        Kind = kind;
        Id = id;
        Length = length;
    }

    public byte Kind { get; }
    public uint Id { get; }
    public int Length { get; }
}

/// <summary>
/// Outbox-scoped encoder that writes standard frames through <see cref="FrameEncoder"/> and
/// stages packable stream item bodies for the outbox's stream buffer.
/// </summary>
public sealed class OutboxEncoder : FrameEncoder
{
    public OutboxEncoder(BinaryWriter writer)
        : base(writer) { }

    internal PendingStreamItem? PendingItem { get; private set; }

    internal void Reset(ushort minor)
    {
        writer.Truncate(0);
        LastFrameStart = null;
        PendingItem = null;
        Minor = minor;
        Validate(false, long.MaxValue);
    }

    public void WriteStreamItem<T>(FrameKind kind, uint id, T value, Action<T, BinaryWriter> write)
    {
        var start = writer.Size;
        try
        {
            write(value, writer);
            EnforceLimit(start);
            LastFrameStart = start;
            PendingItem = new PendingStreamItem((byte)kind, id, writer.Size - start);
        }
        catch
        {
            writer.Truncate(start);
            throw;
        }
    }
}
