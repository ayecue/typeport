using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.TestSupport.ScenarioSetup;

namespace Typeport.Duplex.Tests;

public class ScenarioTests
{
    [Theory]
    [MemberData(nameof(GetUnsecuredScenarios), MemberType = typeof(ScenarioSetup))]
    public void should_run_the_scenario(string name)
    {
        var run = () => Scenario.Run(name);

        var error = Record.Exception(run);
        Assert.Null(error);
    }

    [Theory]
    [MemberData(nameof(GetExcludedScenarios), MemberType = typeof(ScenarioSetup))]
    public void should_skip_the_scenario_of_an_older_major(string name)
    {
        var requirements = Scenario.Load(name)["requires"]!.AsArray();
        Assert.Contains(requirements, item => (string?)item == ScenarioExclusions.Requirement);

        Assert.Skip(ScenarioExclusions.Reason);
    }
}
