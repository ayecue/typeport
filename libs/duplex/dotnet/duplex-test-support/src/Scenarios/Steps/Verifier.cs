using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal sealed class ScenarioVerifier
{
    private readonly ScenarioConnection connection;
    private readonly JsonArray deprecations = [];

    public ScenarioVerifier(ScenarioConnection connection)
    {
        this.connection = connection;
        Channel.OnAck += RecordDeprecation;
    }

    private ScenarioPeer Peer => connection.Local.Peer;

    private DuplexChannel Channel => Peer.Channel;

    public void Verify(JsonObject value, IReadOnlyDictionary<string, ScenarioCall> calls)
    {
        var expectation = new ScenarioExpectation(value);
        expectation.Compare("sent", _ => DescribeSent(), DescribeExpectedBatches);
        expectation.Compare("received", () => TakeAll(connection.Local.ReceivedMessages));
        expectation.Compare(
            "settled",
            outcomeSpec => DescribeOutcomes(outcomeSpec, calls),
            node => node
        );
        expectation.Compare("health", () => Channel.Health.ToString().ToLowerInvariant());
        expectation.Compare("deprecated", () => TakeAll(deprecations));
        expectation.Compare("version", () => Channel.Version?.ToString());
        expectation.Compare("connection", () => Channel.Connection);
        expectation.Compare("closed", () => Channel.CloseReason?.ToString());
        expectation.Compare("ack", () => Peer.Ack);
        expectation.Compare("refusal", () => Peer.Refusal);
        expectation.Finish();
    }

    private void RecordDeprecation(ActiveConnection active)
    {
        if (active.DeprecatedVersion is { } version)
        {
            deprecations.Add(
                new JsonObject
                {
                    ["version"] = version.ToString(),
                    ["note"] = active.DeprecationNote,
                }
            );
        }
    }

    private JsonArray DescribeSent()
    {
        if (connection.Remote != null)
        {
            throw new NotSupportedException("what a secure transport sends can't be read");
        }
        return new JsonArray(
            connection.Local.ReadBatches().Select(batch => (JsonNode)batch.ToString()).ToArray()
        );
    }

    private JsonArray DescribeExpectedBatches(JsonNode? batches) =>
        new(
            batches!
                .AsArray()
                .Select(batch =>
                    (JsonNode)
                        ScenarioBatch.Describe(
                            batch!.AsObject(),
                            connection.Settings.Role,
                            connection.Settings.Protocol
                        )
                )
                .ToArray()
        );

    private static JsonObject DescribeOutcomes(
        JsonNode? outcomeSpec,
        IReadOnlyDictionary<string, ScenarioCall> calls
    ) =>
        new(
            outcomeSpec!
                .AsObject()
                .Select(entry =>
                    KeyValuePair.Create<string, JsonNode?>(
                        entry.Key,
                        calls[entry.Key].DescribeOutcome()
                    )
                )
        );

    private static JsonNode TakeAll(JsonArray values)
    {
        var snapshot = values.DeepClone();
        values.Clear();
        return snapshot;
    }
}
