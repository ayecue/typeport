using Typeport.Duplex.Security.Tests.Support;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.TestSupport.ScenarioSetup;

namespace Typeport.Duplex.Security.Tests;

public class ScenarioTests
{
    [Theory]
    [MemberData(nameof(GetSecurityScenarios), MemberType = typeof(ScenarioSetup))]
    public void should_run_the_scenario(string name)
    {
        var run = () => Scenario.Run(name, new ScenarioSecurity());

        var error = Record.Exception(run);
        Assert.Null(error);
    }
}
