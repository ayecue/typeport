using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Write;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Typecast.Binary.Tests;

public class BinaryTests
{
    [Fact]
    public void should_read_what_it_writes()
    {
        var writer = new BinaryWriter();

        writer.WriteVaruint(16_384);
        writer.WriteString("test");
        var reader = new BinaryReader(writer.ToArray());

        Assert.Equal((16_384ul, "test"), (reader.ReadVaruint(), reader.ReadString()));
        reader.VerifyEnd();
    }

    [Fact]
    public void should_reject_trailing_input()
    {
        var reader = new BinaryReader([1, 2]);

        reader.ReadU8();

        Assert.Throws<DecodeException>(reader.VerifyEnd);
    }

    [Fact]
    public void should_report_the_requirement_a_string_violates()
    {
        var writer = new BinaryWriter();

        writer.WriteString("long");
        var reader = new BinaryReader(writer.ToArray()) { Validates = true };

        var error = Assert.Throws<ValidationException>(() =>
            reader.ReadValidatedString(0, 2, null)
        );

        Assert.Equal(Requirement.MaxLength, error.Requirement);
    }
}
