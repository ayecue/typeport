#nullable enable

namespace Typeport.Typecast.Core.Imports;

/// <summary>Indexed by the importer's minor; each entry is the imported schema's minor.</summary>
public readonly struct ImportMinorMapping
{
    private readonly ushort[] minors;

    public ImportMinorMapping(params ushort[] minors)
    {
        this.minors = minors;
    }

    public ushort Resolve(ushort minor)
    {
        if (minor < minors.Length)
        {
            return minors[minor];
        }

        return minors.Length == 0 ? minor : minors[^1];
    }
}
