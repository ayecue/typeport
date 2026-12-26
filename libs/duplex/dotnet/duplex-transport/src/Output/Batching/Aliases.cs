#nullable enable
using System.Collections.Generic;
using System.Linq;
using Typeport.Duplex.Internal.Frames;

namespace Typeport.Duplex.Internal.Network;

internal sealed class OutboundAliasTable
{
    private const uint FirstAlias = 1;
    private const uint MaxAliases = 8191;

    private readonly Dictionary<ulong, Dictionary<uint, uint>> aliasesByPeer =
        new Dictionary<ulong, Dictionary<uint, uint>>();
    private readonly List<uint> vacantAliases = new List<uint>();
    private readonly List<SliceRoute> releasedRoutes = new List<SliceRoute>();
    private uint nextAlias = FirstAlias;

    public SliceKey GetKey(SliceRoute route)
    {
        if (route.Connection == 0)
        {
            return SliceKey.CreateFromRoute(route);
        }
        aliasesByPeer.TryGetValue(route.PeerKey, out var connections);
        if (connections != null && connections.TryGetValue(route.Connection, out var current))
        {
            return SliceKey.CreateFromAlias(current);
        }
        var alias = Allocate();
        if (alias == null)
        {
            return SliceKey.CreateFromRoute(route);
        }
        if (connections == null)
        {
            connections = new Dictionary<uint, uint>();
            aliasesByPeer[route.PeerKey] = connections;
        }
        connections[route.Connection] = alias.Value;
        return SliceKey.CreateAnnouncement(alias.Value, route);
    }

    public void Release(SliceRoute route) => releasedRoutes.Add(route);

    public void Reclaim()
    {
        foreach (var route in releasedRoutes)
        {
            if (
                route.Connection == 0
                || !aliasesByPeer.TryGetValue(route.PeerKey, out var connections)
            )
            {
                continue;
            }
            if (connections.TryGetValue(route.Connection, out var alias))
            {
                connections.Remove(route.Connection);
                vacantAliases.Add(alias);
            }
        }
        releasedRoutes.Clear();
    }

    public void Clear()
    {
        aliasesByPeer.Clear();
        vacantAliases.Clear();
        releasedRoutes.Clear();
        nextAlias = FirstAlias;
    }

    private uint? Allocate()
    {
        if (vacantAliases.Count > 0)
        {
            var smallest = vacantAliases.Min();
            vacantAliases.Remove(smallest);
            return smallest;
        }
        if (nextAlias > MaxAliases)
        {
            return null;
        }
        return nextAlias++;
    }
}
