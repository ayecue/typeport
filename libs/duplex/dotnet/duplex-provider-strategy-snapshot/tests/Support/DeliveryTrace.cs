using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Provider.Strategy.Snapshot.Tests;

internal static class DeliveryTrace
{
    internal static void Submit(ProviderSnapshotBinding<Status> binding, JsonArray submissions)
    {
        foreach (var submission in submissions)
            binding.Submit(
                CreateMessage(submission![0]!.GetValue<uint>(), submission[1]!.GetValue<int>())
            );
    }

    internal static Status CreateMessage(uint key, int value) => new Status($"value {value}", key);
}
