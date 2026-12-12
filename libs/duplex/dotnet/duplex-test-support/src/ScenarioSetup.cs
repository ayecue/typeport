using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

internal static class ScenarioSetup
{
    public static TheoryData<string> GetApplicableScenarios() => new(Scenario.GetApplicable());
}
