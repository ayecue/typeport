using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Binary.Tests.RulerSchema;
using Xunit;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Tests.Typedef;

public class VersionTests
{
    [Theory]
    [InlineData(0, new byte[] { 0xac, 2 }, 5)]
    [InlineData(1, new byte[] { 0xac, 2, 9 }, 9)]
    public void should_restore_the_default_for_marks_before_minor_one(
        ushort minor,
        byte[] expectedBytes,
        uint marks
    )
    {
        var writer = new BinaryWriter { Minor = minor };
        RulerCodec.Write(writer, new Ruler(300, 9));
        Assert.Equal(expectedBytes, writer.ToArray());

        var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");
        var bytes =
            folder == null
                ? expectedBytes
                : File.ReadAllBytes(Path.Combine(folder, $"ruler-1.{minor}.bin"));
        var reader = new BinaryReader(bytes) { Minor = minor };
        var ruler = RulerCodec.Read(reader);
        reader.VerifyEnd();
        Assert.Equal(300u, ruler.Length);
        Assert.Equal(marks, ruler.Marks);

        writer.Reset();
        writer.Minor = 1;
        RulerCodec.Write(writer, ruler);
        var encodedBytes = writer.ToArray();
        Assert.Equal([0xac, 2, (byte)marks], encodedBytes);
        if (folder != null)
            File.WriteAllBytes(Path.Combine(folder, $"upgraded-1.{minor}.bin"), encodedBytes);
    }

    [Fact]
    public void should_reject_inches_before_minor_one()
    {
        var writer = new BinaryWriter { Minor = 0 };
        var error = Assert.Throws<EncodeException>(() => UnitCodec.Write(writer, Unit.Inch));
        Assert.Equal(EncodeFailure.Unavailable, error.Failure);
    }
}
