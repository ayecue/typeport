using System.Text.Json.Nodes;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Client;
using static Typeport.Duplex.Client.Strategy.Snapshot.Tests.DeliveryTrace;

namespace Typeport.Duplex.Client.Strategy.Snapshot.Tests;

public class TraceTests
{
    [Fact]
    public void should_follow_the_common_delivery_trace()
    {
        var path = Path.Combine(Scenario.Duplex, "fixtures", "delivery.json");
        var pair = new TrackingPair();
        var limits = new SnapshotLimits(3, 240, 80);
        pair.Transports.Local.RegisterStrategy(new Snapshots(limits));
        var observer = pair.CreateObserver(pair.Transports.Local);
        pair.CreateTracker(pair.Transports.Remote);
        pair.Transports.Run();
        var binding = ClientSnapshots.Bind<Position>(
            observer,
            Position.MessageType,
            new SnapshotOptions(limits, 100)
        );
        foreach (var turn in JsonNode.Parse(File.ReadAllText(path))!.AsArray())
        {
            Offer(binding, turn!["offers"]!.AsArray());
            if (turn["prompt"] is { } prompt)
                observer.SendPrompt(CreateMessage(0, prompt.GetValue<int>()));
            if (turn["flush"]?.GetValue<bool>() == true)
                binding.Flush();
            if (turn["afterFlush"] is JsonArray offers)
                Offer(binding, offers);
            pair.Transports.Run();
            Assert.Equal(
                turn["expected"]!.AsArray().Select(value => $"value {value}"),
                pair.Received.Select(message => message.Split(':')[2])
            );
            pair.Received.Clear();
        }
    }
}
