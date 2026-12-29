#nullable enable
using System;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Frames;

internal readonly struct SliceRoute : IEquatable<SliceRoute>
{
    public SliceRoute(Role from, uint channel, uint connection)
    {
        From = from;
        Channel = channel;
        Connection = connection;
    }

    public Role From { get; }

    public uint Channel { get; }

    public uint Connection { get; }

    public ulong PeerKey => (ulong)Channel * 2 + (ulong)From;

    public static SliceRoute Read(BinaryReader reader)
    {
        var from = RoleCodec.Read(reader);
        var channel = reader.ReadFixed32();
        return new SliceRoute(from, channel, reader.ReadFixed32());
    }

    public void Write(BinaryWriter writer)
    {
        RoleCodec.Write(writer, From);
        writer.WriteFixed32(Channel);
        writer.WriteFixed32(Connection);
    }

    public bool Equals(SliceRoute other) =>
        From == other.From && Channel == other.Channel && Connection == other.Connection;

    public override bool Equals(object? other) => other is SliceRoute route && Equals(route);

    public override int GetHashCode() =>
        unchecked((int)(Channel * 31 + Connection * 7 + (uint)From));
}
