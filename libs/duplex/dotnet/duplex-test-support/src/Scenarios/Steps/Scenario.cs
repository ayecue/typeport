using System.Reflection;
using System.Text.Json.Nodes;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.TestSupport;

internal static class Scenario
{
    public static string Duplex => GetPath("Duplex");

    public static string Fixtures => Path.Combine(GetPath("DuplexTests"), "fixtures");

    public static string Folder => Path.Combine(GetPath("DuplexTests"), "scenarios");

    private static string GetPath(string key) =>
        typeof(Scenario)
            .Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .Single(attribute => attribute.Key == key)
            .Value!;

    public static JsonObject Load(string name) =>
        JsonNode.Parse(File.ReadAllText(Path.Combine(Folder, name + ".json")))!.AsObject();

    public static void Run(
        string name,
        IScenarioSecurity? security = null,
        TransportOptions? monitoring = null,
        IChannelObserverFactory? observer = null
    )
    {
        var file = Load(name);
        using var owner = new ScenarioOwner();
        var connection = new ScenarioConnection(
            owner,
            new ScenarioSettings(file, observer),
            security,
            monitoring
        );
        var runner = new ScenarioRunner(owner, connection);
        connection.Start();
        var steps = file["steps"]!.AsArray();
        for (var index = 0; index < steps.Count; index++)
        {
            var step = steps[index]!.AsObject();
            try
            {
                runner.Run(step);
            }
            catch (Exception error)
            {
                throw new InvalidOperationException(
                    $"step {index}, {step.ToJsonString()}:\n{error.Message}",
                    error
                );
            }
        }
    }
}
