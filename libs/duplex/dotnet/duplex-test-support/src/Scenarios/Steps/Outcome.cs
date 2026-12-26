using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal static class ScenarioOutcome
{
    public static JsonObject DescribeResponse(JsonNode? response) =>
        new() { ["response"] = response };

    public static JsonObject DescribeFailure(Enum failure) =>
        new() { ["failed"] = failure.ToString() };

    public static JsonNode DescribeError(ChannelException error)
    {
        if (error.Violation is { } violation)
        {
            return new JsonObject
            {
                ["invalid"] = new JsonObject
                {
                    ["path"] = new JsonArray(
                        violation.Path.Select(position => (JsonNode)position).ToArray()
                    ),
                    ["requirement"] = violation.Requirement.ToString(),
                },
            };
        }
        return error.Kind switch
        {
            ChannelExceptionKind.Unavailable => "unsupported",
            ChannelExceptionKind.ChannelEnd => new JsonObject
            {
                ["closed"] = error.Code.ToString(),
            },
            _ => new JsonObject { ["rejected"] = error.Code.ToString() },
        };
    }

    public static JsonNode DescribeTask<T>(Task<T> task, Func<T, JsonNode> describe)
    {
        if (!task.IsCompleted)
        {
            return "pending";
        }
        try
        {
            return describe(task.GetAwaiter().GetResult());
        }
        catch (ChannelException error)
        {
            return DescribeError(error);
        }
    }
}
