using System.Text.Json.Nodes;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using static Typeport.Duplex.Provider.Strategy.Snapshot.Tests.DeliveryTrace;

namespace Typeport.Duplex.Provider.Strategy.Snapshot.Tests;

public class TraceTests
{
    [Fact]
    public void should_follow_the_common_delivery_trace()
    {
        var path = Path.Combine(Scenario.Fixtures, "delivery.json");
        var pair = new TrackingPair();
        var limits = new SnapshotLimits(3, 240, 80);
        pair.Transports.Local.RegisterStrategy(new SnapshotStrategy(limits));
        var tracker = pair.CreateTracker(pair.Transports.Local);
        pair.CreateObserver(pair.Transports.Remote);
        pair.Transports.Run();
        var binding = ProviderSnapshotBinder.Bind<Status>(
            tracker,
            Status.MessageType,
            new SnapshotOptions(limits, 100)
        );
        foreach (var turn in JsonNode.Parse(File.ReadAllText(path))!.AsArray())
        {
            Submit(binding, turn!["submissions"]!.AsArray());
            if (turn["prompt"] is { } prompt)
                tracker.SendPrompt(CreateMessage(0, prompt.GetValue<int>()));
            if (turn["flush"]?.GetValue<bool>() == true)
                binding.Flush();
            if (turn["afterFlush"] is JsonArray submissions)
                Submit(binding, submissions);
            pair.Transports.Run();
            Assert.Equal(
                turn["expected"]!.AsArray().Select(value => $"value {value}"),
                pair.Trace.Select(message => message.Split(':')[2])
            );
            pair.Trace.Clear();
        }
    }
}
