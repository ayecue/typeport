using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.TestSupport.ScenarioSetup;

namespace Typeport.Duplex.Tests;

public class ScenarioBatchTests
{
    [Theory]
    [InlineData(
        "failureBatch",
        "calculator",
        """
            {"connection": 1, "frames": [
                {"Failure": {"id": 0, "Divide": "Refusal"}},
                {"Failure": {"id": 1, "rejected": "UnhandledMessage"}},
                {"Close": {"reason": "ClosedChannel"}}
            ]}
            """
    )]
    [InlineData(
        "openBatch",
        "login",
        """
            {"connection": 0, "from": "client", "frames": [
                {"Open": {"id": 0, "payload": {"user": "ada", "token": "t0k"}}}
            ]}
            """
    )]
    [InlineData(
        "notificationBatch",
        "calculator",
        """{"connection": 1, "from": "client", "frames": [{"Message": {"Log": {"text": "adding"}}}]}"""
    )]
    public void should_write_the_batch_of_the_fixture(string name, string protocol, string batch)
    {
        var text = ScenarioBatch.Describe(
            JsonNode.Parse(batch)!.AsObject(),
            Role.Provider,
            ScenarioProtocol.Find(protocol)
        );

        var fixture = TestFrames.DecodeHex(FixtureSetup.Fixtures[name]);
        Assert.Equal(TestFrames.Decode(fixture).ToString(), text);
    }

    [Theory]
    [InlineData(
        """{"ResponseStart": {"id": 3, "Count": "Active"}}""",
        "ResponseStart(id 3, body 01)"
    )]
    [InlineData("""{"ResponseItem": {"id": 3, "Count": 200}}""", "ResponseItem(id 3, body c801)")]
    [InlineData("""{"ResponseEnd": {"id": 3, "Count": 6}}""", "ResponseEnd(id 3, body 06)")]
    [InlineData("""{"ResponseEnd": {"id": 3, "Confirm": true}}""", "ResponseEnd(id 3, body 01)")]
    [InlineData("""{"MessageItem": {"id": 3, "Sum": -1}}""", "MessageItem(id 3, body 01)")]
    [InlineData("""{"MessageItem": {"id": 3, "body": "ff"}}""", "MessageItem(id 3, body ff)")]
    [InlineData("""{"MessageEnd": {"id": 3}}""", "MessageEnd(id 3, body )")]
    [InlineData("""{"ResponseCredit": {"id": 3, "count": 31}}""", "ResponseCredit(id 3, count 31)")]
    [InlineData("""{"MessageCredit": {"id": 3, "count": 31}}""", "MessageCredit(id 3, count 31)")]
    [InlineData("""{"Cancel": {"id": 3}}""", "Cancel(id 3)")]
    [InlineData("""{"Failure": {"id": 3, "Divide": "ByZero"}}""", "Failure(id 3, declared 00)")]
    public void should_write_a_frame_that_the_core_reads(string frame, string description)
    {
        var batch = new JsonObject
        {
            ["connection"] = 1u,
            ["frames"] = new JsonArray(JsonNode.Parse(frame)),
        };

        var text = ScenarioBatch.Describe(
            batch,
            Role.Provider,
            ScenarioProtocol.Find("calculator")
        );

        Assert.EndsWith($"from Provider, connection 1, frames [{description}] }}", text);
    }

    [Theory]
    [MemberData(nameof(GetSupportedScenarios), MemberType = typeof(ScenarioSetup))]
    public void should_write_the_frames_of_the_scenario(string name)
    {
        var file = Scenario.Load(name);
        var protocol = ScenarioProtocol.Find((string?)file["protocol"] ?? "calculator");
        var batches = file["steps"]!
            .AsArray()
            .SelectMany(step => step!["expect"]?["sent"]?.AsArray().ToArray() ?? [step["receive"]])
            .OfType<JsonObject>()
            .Where(batch => batch.ContainsKey("frames"));

        Assert.All(
            batches,
            batch => Assert.NotEmpty(ScenarioBatch.Encode(batch, Role.Client, protocol))
        );
    }
}
