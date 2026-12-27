namespace Typeport.Duplex.TestSupport;

internal static class ScenarioManifest
{
    public static IEnumerable<string> Supported =>
        ClientScenarioCatalog.Names.Concat(ProviderScenarios.Names);

    public static IEnumerable<string> Unsecured => Supported.Except(SecurityScenarios.Names);

    public static IEnumerable<string> ReadNames() =>
        Directory
            .GetFiles(Scenario.Folder, "*.json")
            .Select(path => Path.GetFileNameWithoutExtension(path))
            .Order(StringComparer.Ordinal);

    public static string[] FindOmissions(IEnumerable<string> names) =>
        names.Except(Supported).Except(ScenarioExclusions.Names).ToArray();
}
