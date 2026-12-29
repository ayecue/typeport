namespace Typeport.Duplex.TestSupport;

internal static class ScenarioSetup
{
    public static TheoryData<string> GetUnsecuredScenarios() => new(ScenarioManifest.Unsecured);

    public static TheoryData<string> GetSecurityScenarios() => new(SecurityScenarios.Names);

    public static TheoryData<string> GetSupportedScenarios() => new(ScenarioManifest.Supported);

    public static TheoryData<string> GetExcludedScenarios() => new(ScenarioExclusions.Names);
}
