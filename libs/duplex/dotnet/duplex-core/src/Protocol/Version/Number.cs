#nullable enable
using System;

namespace Typeport.Duplex;

public readonly struct VersionNumber : IEquatable<VersionNumber>
{
    public VersionNumber(ushort major, ushort minor)
    {
        Major = major;
        Minor = minor;
    }

    public ushort Major { get; }

    public ushort Minor { get; }

    public static VersionNumber CreateFromVersion(Version version) =>
        new VersionNumber(version.Major, version.Minor);

    public Version ToVersion() => new Version(Major, Minor);

    public VersionNumber SelectLowerMinor(VersionNumber other) =>
        new VersionNumber(Major, Math.Min(Minor, other.Minor));

    public bool Equals(VersionNumber other) => Major == other.Major && Minor == other.Minor;

    public override bool Equals(object? other) => other is VersionNumber version && Equals(version);

    public override int GetHashCode() => (Major << 16) | Minor;

    public override string ToString() => $"{Major}.{Minor}";
}
