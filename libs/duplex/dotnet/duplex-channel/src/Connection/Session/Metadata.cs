#nullable enable
namespace Typeport.Duplex;

public sealed class ActiveConnection
{
    public ActiveConnection(
        uint connection,
        VersionNumber version,
        VersionNumber? deprecatedVersion,
        string? deprecation
    )
    {
        Connection = connection;
        Version = version;
        DeprecatedVersion = deprecatedVersion;
        DeprecationNote = deprecation;
    }

    public uint Connection { get; }

    public VersionNumber Version { get; }

    public VersionNumber? DeprecatedVersion { get; }

    public string? DeprecationNote { get; }
}
