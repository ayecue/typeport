#nullable enable
namespace Typeport.Duplex;

public sealed class VersionInfo
{
    public VersionInfo(uint fingerprint, string? deprecationNote, bool unsupported)
    {
        Fingerprint = fingerprint;
        DeprecationNote = deprecationNote;
        Unsupported = unsupported;
    }

    public uint Fingerprint { get; }

    public string? DeprecationNote { get; }

    public bool Unsupported { get; }
}
