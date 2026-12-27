#nullable enable

namespace Typeport.Typecast.Core.Imports;

/// <summary>Indexed by the importer's minor; each entry is the imported schema's minor.</summary>
public readonly struct ImportMinorMapping
{
    private readonly ushort[]? minors;

    public ImportMinorMapping(params ushort[] minors)
    {
        this.minors = minors;
    }

    public ushort Resolve(ushort minor)
    {
        if (minors == null || minors.Length == 0)
            return minor;

        return minor < minors.Length ? minors[minor] : minors[^1];
    }
}
