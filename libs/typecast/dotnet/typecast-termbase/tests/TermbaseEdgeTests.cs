using Typeport.Typecast.Termbase.Read;
using Typeport.Typecast.Termbase.Write;

namespace Typeport.Typecast.Termbase.Tests;

public class TermbaseEdgeTests
{
    [Fact]
    public void should_roundtrip_byte_ushort_and_uint_units_and_reject_negative_lengths()
    {
        var writer = new TermbaseWriter();
        Assert.Throws<ArgumentOutOfRangeException>(() => writer.WriteLength(-1));

        writer.WriteUnits(new byte[] { 0, 127, 255 });
        writer.WriteUnits(new ushort[] { 0, 4095, 16383, ushort.MaxValue });
        writer.WriteUnits(new uint[] { 0u, 16383u, 16384u, uint.MaxValue });

        var reader = new TermbaseReader(writer.Values, writer.Buffer);
        Assert.Equal(new byte[] { 0, 127, 255 }, reader.ReadUnitsU8());
        Assert.Equal(new ushort[] { 0, 4095, 16383, ushort.MaxValue }, reader.ReadUnitsU16());
        Assert.Equal(new uint[] { 0u, 16383u, 16384u, uint.MaxValue }, reader.ReadUnitsU32());
        reader.VerifyEnd();
    }

    [Fact]
    public void should_reject_invalid_booleans_range_overflows_and_trailing_strings()
    {
        Assert.Throws<FieldException>(() => new TermbaseReader("2", "").ReadBool());
        Assert.Throws<FieldException>(() => new TermbaseReader("-1", "").ReadBool());
        Assert.Throws<FieldException>(() => new TermbaseReader("256", "").ReadU8());
        Assert.Throws<FieldException>(() => new TermbaseReader("-129", "").ReadI8());

        var trailingStrings = new TermbaseReader("1", "x");
        Assert.Equal(1, trailingStrings.ReadI32());
        Assert.Throws<FieldException>(trailingStrings.VerifyEnd);
    }
}
