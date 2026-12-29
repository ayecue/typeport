using Typeport.Typecast.Core.Imports;

namespace Typeport.Typecast.Core.Tests.Imports;

public sealed class ImportMinorMappingTests
{
    [Theory]
    [InlineData((ushort)0)]
    [InlineData((ushort)1)]
    [InlineData((ushort)65535)]
    public void should_use_the_requested_minor_without_a_mapping(ushort minor)
    {
        Assert.Equal(minor, new ImportMinorMapping(Array.Empty<ushort>()).Resolve(minor));
        Assert.Equal(minor, new ImportMinorMapping().Resolve(minor));
        Assert.Equal(minor, default(ImportMinorMapping).Resolve(minor));
    }

    [Fact]
    public void should_resolve_single_entry_for_its_index_and_all_later_minors()
    {
        var mapping = new ImportMinorMapping(7);

        Assert.Equal(7, mapping.Resolve(0));
        Assert.Equal(7, mapping.Resolve(1));
        Assert.Equal(7, mapping.Resolve(ushort.MaxValue));
    }

    [Theory]
    [InlineData((ushort)0, (ushort)0)]
    [InlineData((ushort)1, (ushort)3)]
    [InlineData((ushort)2, (ushort)9)]
    [InlineData((ushort)3, (ushort)9)]
    [InlineData((ushort)4, (ushort)9)]
    [InlineData((ushort)65535, (ushort)9)]
    public void should_index_within_table_and_clamp_to_last_entry_past_end(
        ushort inputMinor,
        ushort expectedMinor
    )
    {
        var mapping = new ImportMinorMapping(0, 3, 9);

        Assert.Equal(expectedMinor, mapping.Resolve(inputMinor));
    }

    [Fact]
    public void should_clamp_to_the_last_entry_in_a_nonmonotonic_table()
    {
        var mapping = new ImportMinorMapping(new ushort[] { 12, 4, 6 });

        Assert.Equal(12, mapping.Resolve(0));
        Assert.Equal(4, mapping.Resolve(1));
        Assert.Equal(6, mapping.Resolve(2));
        Assert.Equal(6, mapping.Resolve(3));
        Assert.Equal(6, mapping.Resolve(1000));
    }
}
