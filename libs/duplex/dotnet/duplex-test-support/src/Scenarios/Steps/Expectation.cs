using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal sealed class ScenarioExpectation(JsonObject expectation)
{
    private readonly HashSet<string> comparedNames = [];
    private readonly List<string> failures = [];

    public void Compare(string name, Func<JsonNode?> read) =>
        Compare(name, _ => read(), expected => expected);

    public void Compare(
        string name,
        Func<JsonNode?, JsonNode?> read,
        Func<JsonNode?, JsonNode?> convert
    )
    {
        comparedNames.Add(name);
        if (!expectation.TryGetPropertyValue(name, out var value))
        {
            return;
        }
        var expected = Normalize(convert(value));
        var actual = Normalize(read(value));
        if (!JsonNode.DeepEquals(actual, expected))
        {
            failures.Add($"{name} {Format(actual)}, expected {Format(expected)}");
        }
    }

    public void Finish()
    {
        foreach (var (name, _) in expectation)
        {
            if (!comparedNames.Contains(name))
            {
                failures.Add($"the C# runner expects no {name}");
            }
        }
        if (failures.Count > 0)
        {
            throw new InvalidOperationException(string.Join("\n", failures));
        }
    }

    // Values of different .NET number types compare equal once they are JSON.
    private static JsonNode? Normalize(JsonNode? value) => JsonNode.Parse(Format(value));

    private static string Format(JsonNode? value) => value?.ToJsonString() ?? "null";
}
