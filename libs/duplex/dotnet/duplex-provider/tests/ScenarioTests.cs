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
}
