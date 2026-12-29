using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.TestSupport.Binary.RulerSchema;
using Xunit;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Tests.Generator;

public class BindingTests
{
    [Fact]
    public void should_encode_the_declared_units_in_order()
    {
        var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");
        byte[] bytes =
            folder == null ? [2, 0, 1] : File.ReadAllBytes(Path.Combine(folder, "units.bin"));
        var reader = new BinaryReader(bytes);
        Assert.Equal(2, reader.ReadLength());
        var first = UnitCodec.Read(reader);
        var second = UnitCodec.Read(reader);
        reader.VerifyEnd();
        Assert.Equal(Unit.Centimeter, first);
        Assert.Equal(Unit.Inch, second);

        var writer = new BinaryWriter();
        writer.WriteLength(2);
        UnitCodec.Write(writer, first);
        UnitCodec.Write(writer, second);
        var output = writer.ToArray();
        Assert.Equal([2, 0, 1], output);
        if (folder != null)
            File.WriteAllBytes(Path.Combine(folder, "units.dotnet.bin"), output);
    }

    [Fact]
    public void should_reject_an_undeclared_unit()
    {
        var error = Assert.Throws<DecodeException>(() => UnitCodec.Read(new BinaryReader([2])));
        Assert.Equal("no member 2 of `Unit`", error.Message);
    }
}
