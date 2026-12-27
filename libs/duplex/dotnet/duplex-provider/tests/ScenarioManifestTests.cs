using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.TestSupport.ScenarioSetup;

namespace Typeport.Duplex.Tests;

public class ScenarioManifestTests
{
    [Fact]
    public void should_list_each_scenario_once()
    {
        var names = ScenarioManifest
            .Supported.Concat(ScenarioExclusions.Names)
            .Order(StringComparer.Ordinal);

        Assert.Equal(ScenarioManifest.ReadNames(), names);
    }

    [Fact]
    public void should_report_an_unlisted_scenario()
    {
        var names = ScenarioManifest.ReadNames().Append("client-does-something-new");

        var omissions = ScenarioManifest.FindOmissions(names);

        Assert.Equal(["client-does-something-new"], omissions);
    }

    [Fact]
    public void should_support_every_scenario_but_the_migrations()
    {
        Assert.Equal(46, ClientScenarioCatalog.Names.Length);
        Assert.Equal(49, ProviderScenarios.Names.Length);
        Assert.Equal(6, SecurityScenarios.Names.Length);
        Assert.Equal(89, ScenarioManifest.Unsecured.Count());
        Assert.Equal(9, ScenarioExclusions.Names.Length);
    }

    [Theory]
    [MemberData(nameof(GetSupportedScenarios), MemberType = typeof(ScenarioSetup))]
    public void should_list_the_scenario_by_what_it_needs(string name)
    {
        var file = Scenario.Load(name);
        var requirements = file["requires"]!.AsArray().Select(item => (string)item!).ToArray();

        Assert.Equal((string?)file["peer"] == "client", ClientScenarioCatalog.Names.Contains(name));
        Assert.Equal(requirements.Contains("security"), SecurityScenarios.Names.Contains(name));
        Assert.DoesNotContain(ScenarioExclusions.Requirement, requirements);
    }
}
