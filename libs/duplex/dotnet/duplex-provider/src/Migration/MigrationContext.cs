#nullable enable

namespace Typeport.Duplex;

/// <summary>Per-connection metadata passed when instantiating a stateful protocol migration.</summary>
public sealed class MigrationContext
{
    public MigrationContext(VersionNumber olderVersion, VersionNumber nativeVersion)
    {
        OlderVersion = olderVersion;
        NativeVersion = nativeVersion;
    }

    public VersionNumber OlderVersion { get; }
    public VersionNumber NativeVersion { get; }
}
