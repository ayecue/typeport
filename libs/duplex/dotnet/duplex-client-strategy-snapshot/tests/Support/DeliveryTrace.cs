using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Snapshot.Tests;

internal static class DeliveryTrace
{
    internal static void Offer(ClientSnapshotBinding<Position> binding, JsonArray offers)
    {
        foreach (var offer in offers)
            binding.Offer(CreateMessage(offer![0]!.GetValue<uint>(), offer[1]!.GetValue<int>()));
    }

    internal static Position CreateMessage(uint key, int value) =>
        new Position(key, $"value {value}");
}
