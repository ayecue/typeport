#nullable enable
using System.Collections.Generic;
using Typeport.Duplex.Internal.Frames;

namespace Typeport.Duplex.Internal.Network;

internal sealed class InboundAliasTable
{
    private const uint MaxAliases = 8191;

    private readonly Dictionary<uint, SliceRoute> routes = new Dictionary<uint, SliceRoute>();

    public SliceRoute? GetRoute(SliceKey key)
    {
        switch (key.Kind)
        {
            case SliceKeyKind.NoAlias:
                return key.Route;
            case SliceKeyKind.Announcement:
                if (key.Alias <= MaxAliases)
                {
                    routes[key.Alias] = key.Route;
                }
                return key.Route;
            default:
                return routes.TryGetValue(key.Alias, out var route) ? route : null;
        }
    }

    public void Clear() => routes.Clear();
}
