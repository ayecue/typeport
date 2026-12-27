using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Snapshot.Tests;

internal static class DeliveryTrace
{
    internal static void Submit(ClientSnapshotBinding<Position> binding, JsonArray submissions)
    {
        foreach (var submission in submissions)
            binding.Submit(
                CreateMessage(submission![0]!.GetValue<uint>(), submission[1]!.GetValue<int>())
            );
    }

    internal static Position CreateMessage(uint key, int value) =>
        new Position(key, $"value {value}");
}
