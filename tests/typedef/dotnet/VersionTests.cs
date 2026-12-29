using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.TestSupport.Binary.RulerSchema;
using Xunit;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Tests.Typedef;

public class VersionTests
{
    [Fact]
    public void should_restore_the_default_for_marks_before_minor_one()
    {
        var vector = TypedefVectorLoader.Load().Versions;
        (ushort Minor, byte[] Expected, uint Marks)[] cases =
        [
            (0, vector.Minor0Bytes, vector.Minor0RestoredMarks),
            (1, vector.Minor1Bytes, vector.Minor1Marks),
        ];

        foreach (var (minor, expectedBytes, marks) in cases)
        {
            var writer = new BinaryWriter { Minor = minor };
            RulerCodec.Write(writer, new Ruler(vector.Length, vector.Marks));
            Assert.Equal(expectedBytes, writer.ToArray());

            var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");
            var bytes =
                folder == null
                    ? expectedBytes
                    : File.ReadAllBytes(Path.Combine(folder, $"ruler-1.{minor}.bin"));
            var reader = new BinaryReader(bytes) { Minor = minor };
            var ruler = RulerCodec.Read(reader);
            reader.VerifyEnd();
            Assert.Equal(vector.Length, ruler.Length);
            Assert.Equal(marks, ruler.Marks);

            writer.Reset();
            writer.Minor = 1;
            RulerCodec.Write(writer, ruler);
            var encodedBytes = writer.ToArray();
            Assert.Equal([.. vector.Minor0Bytes, (byte)marks], encodedBytes);
            if (folder != null)
                File.WriteAllBytes(Path.Combine(folder, $"upgraded-1.{minor}.bin"), encodedBytes);
        }
    }

    [Fact]
    public void should_reject_inches_before_minor_one()
    {
        var writer = new BinaryWriter { Minor = 0 };
        var error = Assert.Throws<EncodeException>(() => UnitCodec.Write(writer, Unit.Inch));
        Assert.Equal(EncodeFailure.Unavailable, error.Failure);
    }
}
