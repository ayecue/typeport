namespace Typeport.Duplex.TestSupport;

internal static class ScenarioExclusions
{
    public const string Requirement = "migration";

    public const string Reason = "The .NET provider doesn't serve an older major.";

    public static readonly string[] Names =
    [
        "migration-connects-a-client-of-the-older-major",
        "migration-names-the-majors-it-serves",
        "migration-refuses-an-older-major-without-a-migration",
        "migration-rewrites-a-declared-failure-down",
        "migration-rewrites-a-message-up-and-its-response-down",
        "migration-rewrites-a-notification-up-by-default",
        "migration-rewrites-a-streamed-response-down-by-default",
        "migration-rewrites-the-stream-of-a-message-up-by-default",
        "migration-rewrites-what-the-provider-sends-down",
    ];
}
