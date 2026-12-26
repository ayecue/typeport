#nullable enable
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Frames;

internal readonly struct SliceKey
{
    private SliceKey(SliceKeyKind kind, uint alias, SliceRoute route)
    {
        Kind = kind;
        Alias = alias;
        Route = route;
    }

    public SliceKeyKind Kind { get; }

    public uint Alias { get; }

    public SliceRoute Route { get; }

    public static SliceKey CreateFromRoute(SliceRoute route) =>
        new SliceKey(SliceKeyKind.NoAlias, 0, route);

    public static SliceKey CreateAnnouncement(uint alias, SliceRoute route) =>
        new SliceKey(SliceKeyKind.Announcement, alias, route);

    public static SliceKey CreateFromAlias(uint alias) =>
        new SliceKey(SliceKeyKind.Alias, alias, default);

    public void Write(BinaryWriter writer)
    {
        switch (Kind)
        {
            case SliceKeyKind.NoAlias:
                writer.WriteU32(0);
                Route.Write(writer);
                break;
            case SliceKeyKind.Announcement:
                writer.WriteU32(Alias * 2 - 1);
                Route.Write(writer);
                break;
            case SliceKeyKind.Alias:
                writer.WriteU32(Alias * 2);
                break;
        }
    }

    public static SliceKey Read(BinaryReader reader)
    {
        var key = reader.ReadU32();
        if (key == 0)
        {
            return CreateFromRoute(SliceRoute.Read(reader));
        }
        if (key % 2 == 1)
        {
            return CreateAnnouncement((key + 1) / 2, SliceRoute.Read(reader));
        }
        return CreateFromAlias(key / 2);
    }
}
