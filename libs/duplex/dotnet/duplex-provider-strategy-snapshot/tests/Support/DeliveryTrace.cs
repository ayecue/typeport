using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Provider.Strategy.Snapshot.Tests;

internal static class DeliveryTrace
{
    internal static void Offer(ProviderSnapshotBinding<Status> binding, JsonArray offers)
    {
        foreach (var offer in offers)
            binding.Offer(CreateMessage(offer![0]!.GetValue<uint>(), offer[1]!.GetValue<int>()));
    }

    internal static Status CreateMessage(uint key, int value) => new Status($"value {value}", key);
}
